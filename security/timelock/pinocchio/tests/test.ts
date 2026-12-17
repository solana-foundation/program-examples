import {
    AccountRole,
    type Address,
    appendTransactionMessageInstruction,
    createTransactionMessage,
    generateKeyPairSigner,
    getAddressEncoder,
    getI64Encoder,
    getProgramDerivedAddress,
    getU64Encoder,
    type Instruction,
    type KeyPairSigner,
    lamports,
    pipe,
    setTransactionMessageFeePayerSigner,
    signTransactionMessageWithSigners,
} from '@solana/kit';
import { getTransferSolInstruction, SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM, type TransactionMetadata } from 'litesvm';

const PROGRAM_SO = 'tests/fixtures/timelock_pinocchio_program.so';

const TIMELOCK_ACCOUNT_SIZE = 108n;
const DELAY_SECONDS = 3_600n;
const MAX_DELAY_SECONDS = 30n * 86_400n;
const LAMPORTS_PER_SOL = 1_000_000_000n;
const TIMELOCK_FUNDING = 5n * LAMPORTS_PER_SOL;
const WITHDRAWAL_AMOUNT = LAMPORTS_PER_SOL;

const TimelockError = {
    InvalidDelay: 0,
    AlreadyPending: 1,
    NoPending: 2,
    NotReady: 3,
    WrongDestination: 4,
    BelowRentExemption: 5,
    InvalidAmount: 6,
    InvalidDestination: 7,
} as const;

type SendResult = TransactionMetadata | FailedTransactionMetadata;

describe('Timelock (Pinocchio)', () => {
    let svm: LiteSVM;
    let programId: Address;
    let admin: KeyPairSigner;
    let timelock: Address;

    async function fundedSigner(): Promise<KeyPairSigner> {
        const signer = await generateKeyPairSigner();
        svm.airdrop(signer.address, lamports(10n * LAMPORTS_PER_SOL));
        return signer;
    }

    async function uninitializedTimelock() {
        const otherAdmin = await fundedSigner();
        return { otherAdmin, otherTimelock: await timelockAddressFor(otherAdmin.address) };
    }

    async function timelockAddressFor(owner: Address, id = 0n): Promise<Address> {
        const [address] = await getProgramDerivedAddress({
            programAddress: programId,
            seeds: ['timelock', getAddressEncoder().encode(owner), getU64Encoder().encode(id)],
        });
        return address;
    }

    async function send(feePayer: KeyPairSigner, instruction: Instruction): Promise<SendResult> {
        const message = pipe(
            createTransactionMessage({ version: 0 }),
            m => setTransactionMessageFeePayerSigner(feePayer, m),
            m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
            m => appendTransactionMessageInstruction(instruction, m),
        );
        return svm.sendTransaction(await signTransactionMessageWithSigners(message));
    }

    function assertSucceeded(result: SendResult) {
        if (result instanceof FailedTransactionMetadata) {
            assert.fail(`${result.err()}\n${result.meta().logs().join('\n')}`);
        }
    }

    function assertFailedWith(result: SendResult, error: string) {
        assert.instanceOf(result, FailedTransactionMetadata);
        assert.equal(result.err().toString(), `TransactionErrorInstructionError { index: 0, error: ${error} }`);
    }

    function assertTimelockError(result: SendResult, code: number) {
        assertFailedWith(result, `InstructionErrorCustom { code: ${code} }`);
    }

    function initializeIx(signer: KeyPairSigner, timelockAddress: Address, delay: bigint, id = 0n) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer },
                { address: timelockAddress, role: AccountRole.WRITABLE },
                { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
            ],
            data: Uint8Array.of(0, ...getU64Encoder().encode(id), ...getI64Encoder().encode(delay)),
        };
    }

    function proposeIx(
        signer: KeyPairSigner,
        destination: Address,
        amount: bigint,
        timelockAddress: Address = timelock,
    ) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.READONLY_SIGNER as const, signer },
                { address: timelockAddress, role: AccountRole.WRITABLE },
                { address: destination, role: AccountRole.READONLY },
            ],
            data: Uint8Array.of(1, ...getU64Encoder().encode(amount)),
        };
    }

    function setDelayIx(signer: KeyPairSigner, delay: bigint) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.READONLY_SIGNER as const, signer },
                { address: timelock, role: AccountRole.WRITABLE },
            ],
            data: Uint8Array.of(4, ...getI64Encoder().encode(delay)),
        };
    }

    function executeIx(destination?: Address, timelockAddress: Address = timelock) {
        return {
            programAddress: programId,
            accounts: [
                { address: timelockAddress, role: AccountRole.WRITABLE },
                ...(destination ? [{ address: destination, role: AccountRole.WRITABLE }] : []),
            ],
            data: Uint8Array.of(2),
        };
    }

    function cancelIx(signer: KeyPairSigner) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.READONLY_SIGNER as const, signer },
                { address: timelock, role: AccountRole.WRITABLE },
            ],
            data: Uint8Array.of(3),
        };
    }

    function withoutAdminSignature<T extends { accounts: readonly { address: Address }[] }>(instruction: T) {
        const [adminMeta, ...rest] = instruction.accounts;
        return { ...instruction, accounts: [{ address: adminMeta.address, role: AccountRole.WRITABLE }, ...rest] };
    }

    function now(): bigint {
        return svm.getClock().unixTimestamp;
    }

    function warpTo(unixTimestamp: bigint) {
        const clock = svm.getClock();
        clock.unixTimestamp = unixTimestamp;
        svm.setClock(clock);
    }

    function balanceOf(address: Address): bigint {
        return svm.getBalance(address) ?? 0n;
    }

    function timelockData(address: Address = timelock): Uint8Array {
        const account = svm.getAccount(address);
        assert(account.exists);
        return Uint8Array.from(account.data);
    }

    async function proposeWithdrawal(destination: Address, amount: bigint): Promise<bigint> {
        const eta = now() + DELAY_SECONDS;
        assertSucceeded(await send(admin, proposeIx(admin, destination, amount)));
        return eta;
    }

    beforeEach(async () => {
        svm = new LiteSVM();
        programId = (await generateKeyPairSigner()).address;
        svm.addProgramFromFile(programId, PROGRAM_SO);

        admin = await fundedSigner();
        timelock = await timelockAddressFor(admin.address);
        assertSucceeded(await send(admin, initializeIx(admin, timelock, DELAY_SECONDS)));
        assertSucceeded(
            await send(
                admin,
                getTransferSolInstruction({ source: admin, destination: timelock, amount: TIMELOCK_FUNDING }),
            ),
        );
    });

    it('Initialize rejects a zero delay and a delay above 30 days', async () => {
        const { otherAdmin, otherTimelock } = await uninitializedTimelock();

        assertTimelockError(
            await send(otherAdmin, initializeIx(otherAdmin, otherTimelock, 0n)),
            TimelockError.InvalidDelay,
        );
        assertTimelockError(
            await send(otherAdmin, initializeIx(otherAdmin, otherTimelock, MAX_DELAY_SECONDS + 1n)),
            TimelockError.InvalidDelay,
        );
        assert.isFalse(svm.getAccount(otherTimelock).exists);

        assertSucceeded(await send(otherAdmin, initializeIx(otherAdmin, otherTimelock, MAX_DELAY_SECONDS)));
    });

    it('Initialize still works when someone funded the timelock address first', async () => {
        const { otherAdmin, otherTimelock } = await uninitializedTimelock();
        const griefer = await fundedSigner();
        assertSucceeded(
            await send(
                griefer,
                getTransferSolInstruction({
                    source: griefer,
                    destination: otherTimelock,
                    amount: svm.minimumBalanceForRentExemption(0n),
                }),
            ),
        );

        assertSucceeded(await send(otherAdmin, initializeIx(otherAdmin, otherTimelock, DELAY_SECONDS)));

        const account = svm.getAccount(otherTimelock);
        assert(account.exists);
        assert.equal(account.programAddress, programId);
        assert.equal(BigInt(account.data.length), TIMELOCK_ACCOUNT_SIZE);
        assert.equal(account.lamports, svm.minimumBalanceForRentExemption(TIMELOCK_ACCOUNT_SIZE));
        assert.deepEqual([...account.data.subarray(0, 2)], [1, 1]);
    });

    it('Initialize, propose and cancel require the admin signature', async () => {
        const feePayer = await fundedSigner();
        const { otherAdmin, otherTimelock } = await uninitializedTimelock();
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(initializeIx(otherAdmin, otherTimelock, DELAY_SECONDS))),
            'MissingRequiredSignature',
        );
        assert.isFalse(svm.getAccount(otherTimelock).exists);

        const destination = (await generateKeyPairSigner()).address;
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(proposeIx(admin, destination, WITHDRAWAL_AMOUNT))),
            'MissingRequiredSignature',
        );

        await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const before = timelockData();
        assertFailedWith(await send(feePayer, withoutAdminSignature(cancelIx(admin))), 'MissingRequiredSignature');
        assert.deepEqual(timelockData(), before);
    });

    it('Propose rejects a zero amount and the timelock itself as destination', async () => {
        const before = timelockData();

        assertTimelockError(
            await send(admin, proposeIx(admin, (await generateKeyPairSigner()).address, 0n)),
            TimelockError.InvalidAmount,
        );
        assertTimelockError(
            await send(admin, proposeIx(admin, timelock, WITHDRAWAL_AMOUNT)),
            TimelockError.InvalidDestination,
        );
        assert.deepEqual(timelockData(), before);
    });

    it('Only the admin can propose a withdrawal', async () => {
        const attacker = await fundedSigner();
        const before = timelockData();

        assertFailedWith(
            await send(attacker, proposeIx(attacker, attacker.address, WITHDRAWAL_AMOUNT)),
            'IncorrectAuthority',
        );
        assert.deepEqual(timelockData(), before);
    });

    it('Execute fails with NotReady one second before the eta', async () => {
        const destination = (await generateKeyPairSigner()).address;
        const eta = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const executor = await fundedSigner();

        warpTo(eta - 1n);
        assertTimelockError(await send(executor, executeIx(destination)), TimelockError.NotReady);
        assert.equal(balanceOf(destination), 0n);
    });

    it('Anyone can execute once the eta is reached, and the destination receives exactly the amount', async () => {
        const destination = (await generateKeyPairSigner()).address;
        const eta = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const executor = await fundedSigner();

        warpTo(eta);
        const timelockBefore = balanceOf(timelock);
        assertSucceeded(await send(executor, executeIx(destination)));

        assert.equal(balanceOf(destination), WITHDRAWAL_AMOUNT);
        assert.equal(balanceOf(timelock), timelockBefore - WITHDRAWAL_AMOUNT);

        svm.expireBlockhash();
        assertTimelockError(await send(executor, executeIx(destination)), TimelockError.NoPending);
    });

    it('An admin can run several timelocks, each with its own pending withdrawal', async () => {
        const second = await timelockAddressFor(admin.address, 1n);
        assert.notEqual(second, timelock);
        assertFailedWith(await send(admin, initializeIx(admin, second, DELAY_SECONDS, 2n)), 'InvalidSeeds');
        assertSucceeded(await send(admin, initializeIx(admin, second, DELAY_SECONDS, 1n)));
        assertSucceeded(
            await send(
                admin,
                getTransferSolInstruction({ source: admin, destination: second, amount: 2n * WITHDRAWAL_AMOUNT }),
            ),
        );

        const firstDestination = (await generateKeyPairSigner()).address;
        const secondDestination = (await generateKeyPairSigner()).address;
        const eta = await proposeWithdrawal(firstDestination, WITHDRAWAL_AMOUNT);
        assertSucceeded(await send(admin, proposeIx(admin, secondDestination, WITHDRAWAL_AMOUNT, second)));
        const firstPending = timelockData();

        warpTo(eta);
        assertSucceeded(await send(admin, executeIx(secondDestination, second)));

        assert.equal(balanceOf(secondDestination), WITHDRAWAL_AMOUNT);
        assert.equal(balanceOf(firstDestination), 0n);
        assert.deepEqual(timelockData(), firstPending);
        svm.expireBlockhash();
        assertTimelockError(await send(admin, executeIx(secondDestination, second)), TimelockError.NoPending);
    });

    it('Propose refuses to overwrite a pending withdrawal', async () => {
        const destination = (await generateKeyPairSigner()).address;
        await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const before = timelockData();

        const attackerDestination = (await generateKeyPairSigner()).address;
        assertTimelockError(
            await send(admin, proposeIx(admin, attackerDestination, 2n * WITHDRAWAL_AMOUNT)),
            TimelockError.AlreadyPending,
        );
        assert.deepEqual(timelockData(), before);
    });

    it('Cancel clears the pending withdrawal so it can never execute', async () => {
        const destination = (await generateKeyPairSigner()).address;
        const eta = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);

        assertSucceeded(await send(admin, cancelIx(admin)));

        warpTo(eta);
        const executor = await fundedSigner();
        assertTimelockError(await send(executor, executeIx(destination)), TimelockError.NoPending);
        assert.equal(balanceOf(destination), 0n);
    });

    it('Execute pays only the proposed destination', async () => {
        const destination = (await generateKeyPairSigner()).address;
        const eta = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const executor = await fundedSigner();

        warpTo(eta);
        const otherDestination = (await generateKeyPairSigner()).address;
        assertTimelockError(await send(executor, executeIx(otherDestination)), TimelockError.WrongDestination);
        assert.equal(balanceOf(otherDestination), 0n);
    });

    it('Execute refuses to leave the timelock below rent exemption', async () => {
        const rentExemptMinimum = svm.minimumBalanceForRentExemption(TIMELOCK_ACCOUNT_SIZE);
        const timelockBalance = balanceOf(timelock);
        const destination = (await generateKeyPairSigner()).address;
        const eta = await proposeWithdrawal(destination, timelockBalance - rentExemptMinimum + 1n);
        const executor = await fundedSigner();

        warpTo(eta);
        assertTimelockError(await send(executor, executeIx(destination)), TimelockError.BelowRentExemption);
        assert.equal(balanceOf(timelock), timelockBalance);
    });

    it('Only the admin can cancel a pending withdrawal', async () => {
        const destination = (await generateKeyPairSigner()).address;
        await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const before = timelockData();
        const attacker = await fundedSigner();

        assertFailedWith(await send(attacker, cancelIx(attacker)), 'IncorrectAuthority');
        assert.deepEqual(timelockData(), before);
    });

    it('Execute rejects a copied timelock account at an address that is not the PDA', async () => {
        const attacker = await fundedSigner();
        const forgedData = timelockData();
        forgedData.set(getI64Encoder().encode(now() - 1n), 51);
        forgedData[59] = 0;
        forgedData.set(getU64Encoder().encode(WITHDRAWAL_AMOUNT), 60);
        forgedData.set(getAddressEncoder().encode(attacker.address), 68);

        const forged = (await generateKeyPairSigner()).address;
        svm.setAccount({
            address: forged,
            data: forgedData,
            executable: false,
            lamports: lamports(TIMELOCK_FUNDING),
            programAddress: programId,
            space: TIMELOCK_ACCOUNT_SIZE,
        });

        assertFailedWith(await send(attacker, executeIx(attacker.address, forged)), 'InvalidSeeds');
        assert.equal(balanceOf(forged), TIMELOCK_FUNDING);
    });

    it('Every instruction rejects instruction data of the wrong length', async () => {
        const destination = (await generateKeyPairSigner()).address;
        const { otherAdmin, otherTimelock } = await uninitializedTimelock();
        const before = timelockData();

        const initialize = initializeIx(otherAdmin, otherTimelock, DELAY_SECONDS);
        assertFailedWith(
            await send(otherAdmin, { ...initialize, data: Uint8Array.of(...initialize.data, 0) }),
            'InvalidInstructionData',
        );
        const propose = proposeIx(admin, destination, WITHDRAWAL_AMOUNT);
        assertFailedWith(
            await send(admin, { ...propose, data: propose.data.subarray(0, 8) }),
            'InvalidInstructionData',
        );
        assertFailedWith(
            await send(admin, { ...propose, data: Uint8Array.of(...propose.data, 0) }),
            'InvalidInstructionData',
        );
        const setDelay = setDelayIx(admin, DELAY_SECONDS);
        assertFailedWith(
            await send(admin, { ...setDelay, data: Uint8Array.of(...setDelay.data, 0) }),
            'InvalidInstructionData',
        );
        assert.isFalse(svm.getAccount(otherTimelock).exists);
        assert.deepEqual(timelockData(), before);

        const eta = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const pending = timelockData();
        warpTo(eta);
        assertFailedWith(
            await send(admin, { ...executeIx(destination), data: Uint8Array.of(2, ...getU64Encoder().encode(1n)) }),
            'InvalidInstructionData',
        );
        assertFailedWith(
            await send(admin, { ...cancelIx(admin), data: Uint8Array.of(3, 0) }),
            'InvalidInstructionData',
        );
        assert.deepEqual(timelockData(), pending);
        assert.equal(balanceOf(destination), 0n);
    });

    it('Initialize cannot run again on an existing timelock', async () => {
        const destination = (await generateKeyPairSigner()).address;
        await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const before = timelockData();

        assertFailedWith(await send(admin, initializeIx(admin, timelock, 1n)), 'AccountAlreadyInitialized');
        assert.deepEqual(timelockData(), before);
    });

    it('Propose refuses an eta that would read back as nothing pending', async () => {
        warpTo(-DELAY_SECONDS);
        const before = timelockData();

        assertFailedWith(
            await send(admin, proposeIx(admin, (await generateKeyPairSigner()).address, WITHDRAWAL_AMOUNT)),
            'ArithmeticOverflow',
        );
        assert.deepEqual(timelockData(), before);
    });

    it('A delay change waits out the current delay, then applies to the next withdrawal', async () => {
        const newDelay = 2n * DELAY_SECONDS;
        const eta = now() + DELAY_SECONDS;
        assertSucceeded(await send(admin, setDelayIx(admin, newDelay)));
        const executor = await fundedSigner();

        warpTo(eta - 1n);
        assertTimelockError(await send(executor, executeIx()), TimelockError.NotReady);
        warpTo(eta);
        svm.expireBlockhash();
        assertSucceeded(await send(executor, executeIx()));

        const destination = (await generateKeyPairSigner()).address;
        const proposedAt = now();
        assertSucceeded(await send(admin, proposeIx(admin, destination, WITHDRAWAL_AMOUNT)));
        warpTo(proposedAt + newDelay - 1n);
        assertTimelockError(await send(executor, executeIx(destination)), TimelockError.NotReady);
        warpTo(proposedAt + newDelay);
        svm.expireBlockhash();
        assertSucceeded(await send(executor, executeIx(destination)));
        assert.equal(balanceOf(destination), WITHDRAWAL_AMOUNT);
    });

    it('A delay change must come from the admin and stay within 1 second to 30 days', async () => {
        const before = timelockData();
        const attacker = await fundedSigner();

        assertTimelockError(await send(admin, setDelayIx(admin, 0n)), TimelockError.InvalidDelay);
        assertTimelockError(await send(admin, setDelayIx(admin, MAX_DELAY_SECONDS + 1n)), TimelockError.InvalidDelay);
        assertFailedWith(await send(attacker, setDelayIx(attacker, DELAY_SECONDS)), 'IncorrectAuthority');
        assertFailedWith(
            await send(attacker, withoutAdminSignature(setDelayIx(admin, DELAY_SECONDS))),
            'MissingRequiredSignature',
        );
        assert.deepEqual(timelockData(), before);
    });

    it('A pending delay change holds the only pending slot until it runs or is cancelled', async () => {
        const destination = (await generateKeyPairSigner()).address;
        const eta = now() + DELAY_SECONDS;
        assertSucceeded(await send(admin, setDelayIx(admin, 2n * DELAY_SECONDS)));

        assertTimelockError(
            await send(admin, proposeIx(admin, destination, WITHDRAWAL_AMOUNT)),
            TimelockError.AlreadyPending,
        );
        assertSucceeded(await send(admin, cancelIx(admin)));

        warpTo(eta);
        assertTimelockError(await send(admin, executeIx()), TimelockError.NoPending);
    });

    it('Execute rejects a pending action with an unknown type', async () => {
        const destination = (await generateKeyPairSigner()).address;
        const eta = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const account = svm.getAccount(timelock);
        assert(account.exists);
        const data = Uint8Array.from(account.data);
        data[59] = 2;
        svm.setAccount({ ...account, data });

        warpTo(eta);
        assertFailedWith(await send(admin, executeIx(destination)), 'InvalidAccountData');
        assert.equal(balanceOf(destination), 0n);
    });

    it('Every instruction rejects a timelock with the wrong discriminator or version', async () => {
        const destination = (await generateKeyPairSigner()).address;
        const eta = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const account = svm.getAccount(timelock);
        assert(account.exists);
        warpTo(eta);

        for (const offset of [0, 1]) {
            const data = Uint8Array.from(account.data);
            data[offset] = 2;
            svm.setAccount({ ...account, data });
            svm.expireBlockhash();

            assertFailedWith(await send(admin, executeIx(destination)), 'InvalidAccountData');
            assertFailedWith(await send(admin, cancelIx(admin)), 'InvalidAccountData');
            assertFailedWith(await send(admin, setDelayIx(admin, DELAY_SECONDS)), 'InvalidAccountData');
        }
        assert.equal(balanceOf(destination), 0n);
    });

    it('The timelock account must be exactly its expected size', async () => {
        const account = svm.getAccount(timelock);
        assert(account.exists);
        svm.setAccount({
            ...account,
            data: Uint8Array.of(...account.data, 0),
            space: TIMELOCK_ACCOUNT_SIZE + 1n,
        });

        assertFailedWith(
            await send(admin, proposeIx(admin, (await generateKeyPairSigner()).address, WITHDRAWAL_AMOUNT)),
            'InvalidAccountData',
        );
    });
});
