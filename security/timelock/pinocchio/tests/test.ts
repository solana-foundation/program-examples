import {
    AccountRole,
    type Address,
    appendTransactionMessageInstruction,
    createTransactionMessage,
    generateKeyPairSigner,
    getAddressEncoder,
    getI64Encoder,
    getProgramDerivedAddress,
    getU64Decoder,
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

const VAULT_ACCOUNT_SIZE = 59n;
const PROPOSAL_ACCOUNT_SIZE = 100n;
const VAULT_NEXT_PROPOSAL_OFFSET = 51;
const PROPOSAL_KIND_OFFSET = 51;
const DELAY_SECONDS = 3_600n;
const MAX_DELAY_SECONDS = 30n * 86_400n;
const LAMPORTS_PER_SOL = 1_000_000_000n;
const VAULT_FUNDING = 5n * LAMPORTS_PER_SOL;
const WITHDRAWAL_AMOUNT = LAMPORTS_PER_SOL;

const TimelockError = {
    InvalidDelay: 0,
    NotReady: 1,
    WrongDestination: 2,
    BelowRentExemption: 3,
    InvalidAmount: 4,
    InvalidDestination: 5,
    WrongVault: 6,
} as const;

type SendResult = TransactionMetadata | FailedTransactionMetadata;

describe('Timelock (Pinocchio)', () => {
    let svm: LiteSVM;
    let programId: Address;
    let admin: KeyPairSigner;
    let vault: Address;

    async function fundedSigner(): Promise<KeyPairSigner> {
        const signer = await generateKeyPairSigner();
        svm.airdrop(signer.address, lamports(20n * LAMPORTS_PER_SOL));
        return signer;
    }

    async function randomAddress(): Promise<Address> {
        return (await generateKeyPairSigner()).address;
    }

    async function vaultAddressFor(owner: Address, id = 0n): Promise<Address> {
        const [address] = await getProgramDerivedAddress({
            programAddress: programId,
            seeds: ['vault', getAddressEncoder().encode(owner), getU64Encoder().encode(id)],
        });
        return address;
    }

    async function nextProposalAddress(vaultAddress: Address = vault): Promise<Address> {
        const index = getU64Decoder().decode(accountData(vaultAddress), VAULT_NEXT_PROPOSAL_OFFSET);
        const [address] = await getProgramDerivedAddress({
            programAddress: programId,
            seeds: ['proposal', getAddressEncoder().encode(vaultAddress), getU64Encoder().encode(index)],
        });
        return address;
    }

    async function uninitializedVault() {
        const otherAdmin = await fundedSigner();
        return { otherAdmin, otherVault: await vaultAddressFor(otherAdmin.address) };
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

    function initializeIx(signer: KeyPairSigner, vaultAddress: Address, delay: bigint, id = 0n) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer },
                { address: vaultAddress, role: AccountRole.WRITABLE },
                { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
            ],
            data: Uint8Array.of(0, ...getU64Encoder().encode(id), ...getI64Encoder().encode(delay)),
        };
    }

    function proposeWithdrawIx(
        signer: KeyPairSigner,
        proposal: Address,
        destination: Address,
        amount: bigint,
        vaultAddress: Address = vault,
    ) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer },
                { address: vaultAddress, role: AccountRole.WRITABLE },
                { address: proposal, role: AccountRole.WRITABLE },
                { address: destination, role: AccountRole.READONLY },
                { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
            ],
            data: Uint8Array.of(1, ...getU64Encoder().encode(amount)),
        };
    }

    function proposeSetDelayIx(signer: KeyPairSigner, proposal: Address, delay: bigint) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer },
                { address: vault, role: AccountRole.WRITABLE },
                { address: proposal, role: AccountRole.WRITABLE },
                { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
            ],
            data: Uint8Array.of(4, ...getI64Encoder().encode(delay)),
        };
    }

    function executeIx(
        proposal: Address,
        destination?: Address,
        {
            vaultAddress = vault,
            rentRecipient = admin.address,
        }: { vaultAddress?: Address; rentRecipient?: Address } = {},
    ) {
        return {
            programAddress: programId,
            accounts: [
                { address: vaultAddress, role: AccountRole.WRITABLE },
                { address: proposal, role: AccountRole.WRITABLE },
                { address: rentRecipient, role: AccountRole.WRITABLE },
                ...(destination ? [{ address: destination, role: AccountRole.WRITABLE }] : []),
            ],
            data: Uint8Array.of(2),
        };
    }

    function cancelIx(signer: KeyPairSigner, proposal: Address, vaultAddress: Address = vault) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer },
                { address: vaultAddress, role: AccountRole.READONLY },
                { address: proposal, role: AccountRole.WRITABLE },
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

    function accountData(address: Address): Uint8Array {
        const account = svm.getAccount(address);
        assert(account.exists);
        return Uint8Array.from(account.data);
    }

    function overwriteByte(address: Address, offset: number, value: number) {
        const account = svm.getAccount(address);
        assert(account.exists);
        const data = Uint8Array.from(account.data);
        data[offset] = value;
        svm.setAccount({ ...account, data });
    }

    async function proposeWithdrawal(destination: Address, amount: bigint, vaultAddress: Address = vault) {
        const proposal = await nextProposalAddress(vaultAddress);
        const eta = now() + DELAY_SECONDS;
        assertSucceeded(await send(admin, proposeWithdrawIx(admin, proposal, destination, amount, vaultAddress)));
        return { proposal, eta };
    }

    async function proposeDelayChange(delay: bigint) {
        const proposal = await nextProposalAddress();
        const eta = now() + DELAY_SECONDS;
        assertSucceeded(await send(admin, proposeSetDelayIx(admin, proposal, delay)));
        return { proposal, eta };
    }

    async function initializeFundedVault(id: bigint): Promise<Address> {
        const address = await vaultAddressFor(admin.address, id);
        assertSucceeded(await send(admin, initializeIx(admin, address, DELAY_SECONDS, id)));
        assertSucceeded(
            await send(
                admin,
                getTransferSolInstruction({ source: admin, destination: address, amount: VAULT_FUNDING }),
            ),
        );
        return address;
    }

    beforeEach(async () => {
        svm = new LiteSVM();
        programId = (await generateKeyPairSigner()).address;
        svm.addProgramFromFile(programId, PROGRAM_SO);

        admin = await fundedSigner();
        vault = await initializeFundedVault(0n);
    });

    it('Initialize rejects a zero delay and a delay above 30 days', async () => {
        const { otherAdmin, otherVault } = await uninitializedVault();

        assertTimelockError(
            await send(otherAdmin, initializeIx(otherAdmin, otherVault, 0n)),
            TimelockError.InvalidDelay,
        );
        assertTimelockError(
            await send(otherAdmin, initializeIx(otherAdmin, otherVault, MAX_DELAY_SECONDS + 1n)),
            TimelockError.InvalidDelay,
        );
        assert.isFalse(svm.getAccount(otherVault).exists);

        assertSucceeded(await send(otherAdmin, initializeIx(otherAdmin, otherVault, MAX_DELAY_SECONDS)));
    });

    it('Initialize still works when someone funded the vault address first', async () => {
        const { otherAdmin, otherVault } = await uninitializedVault();
        const griefer = await fundedSigner();
        assertSucceeded(
            await send(
                griefer,
                getTransferSolInstruction({
                    source: griefer,
                    destination: otherVault,
                    amount: svm.minimumBalanceForRentExemption(0n),
                }),
            ),
        );

        assertSucceeded(await send(otherAdmin, initializeIx(otherAdmin, otherVault, DELAY_SECONDS)));

        const account = svm.getAccount(otherVault);
        assert(account.exists);
        assert.equal(account.programAddress, programId);
        assert.equal(BigInt(account.data.length), VAULT_ACCOUNT_SIZE);
        assert.equal(account.lamports, svm.minimumBalanceForRentExemption(VAULT_ACCOUNT_SIZE));
        assert.deepEqual([...account.data.subarray(0, 2)], [1, 1]);
    });

    it('Initialize cannot run again on an existing vault', async () => {
        const before = accountData(vault);

        assertFailedWith(await send(admin, initializeIx(admin, vault, 1n)), 'AccountAlreadyInitialized');
        assert.deepEqual(accountData(vault), before);
    });

    it('Every admin instruction requires the admin signature', async () => {
        const feePayer = await fundedSigner();
        const { otherAdmin, otherVault } = await uninitializedVault();
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(initializeIx(otherAdmin, otherVault, DELAY_SECONDS))),
            'MissingRequiredSignature',
        );
        assert.isFalse(svm.getAccount(otherVault).exists);

        const proposal = await nextProposalAddress();
        assertFailedWith(
            await send(
                feePayer,
                withoutAdminSignature(proposeWithdrawIx(admin, proposal, await randomAddress(), WITHDRAWAL_AMOUNT)),
            ),
            'MissingRequiredSignature',
        );
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(proposeSetDelayIx(admin, proposal, DELAY_SECONDS))),
            'MissingRequiredSignature',
        );
        assert.isFalse(svm.getAccount(proposal).exists);

        await proposeWithdrawal(await randomAddress(), WITHDRAWAL_AMOUNT);
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(cancelIx(admin, proposal))),
            'MissingRequiredSignature',
        );
        assert.isTrue(svm.getAccount(proposal).exists);
    });

    it('Only the admin can propose or cancel', async () => {
        const attacker = await fundedSigner();
        const proposal = await nextProposalAddress();

        assertFailedWith(
            await send(attacker, proposeWithdrawIx(attacker, proposal, attacker.address, WITHDRAWAL_AMOUNT)),
            'IncorrectAuthority',
        );
        assertFailedWith(
            await send(attacker, proposeSetDelayIx(attacker, proposal, DELAY_SECONDS)),
            'IncorrectAuthority',
        );
        assert.isFalse(svm.getAccount(proposal).exists);

        await proposeWithdrawal(await randomAddress(), WITHDRAWAL_AMOUNT);
        assertFailedWith(await send(attacker, cancelIx(attacker, proposal)), 'IncorrectAuthority');
        assert.isTrue(svm.getAccount(proposal).exists);
    });

    it('Propose rejects a zero amount and the vault or proposal as destination', async () => {
        const proposal = await nextProposalAddress();

        assertTimelockError(
            await send(admin, proposeWithdrawIx(admin, proposal, await randomAddress(), 0n)),
            TimelockError.InvalidAmount,
        );
        assertTimelockError(
            await send(admin, proposeWithdrawIx(admin, proposal, vault, WITHDRAWAL_AMOUNT)),
            TimelockError.InvalidDestination,
        );
        assertTimelockError(
            await send(admin, proposeWithdrawIx(admin, proposal, proposal, WITHDRAWAL_AMOUNT)),
            TimelockError.InvalidDestination,
        );
        assert.isFalse(svm.getAccount(proposal).exists);
    });

    it('Propose fails cleanly when the eta would overflow', async () => {
        warpTo(2n ** 63n - 1n);
        const proposal = await nextProposalAddress();

        assertFailedWith(
            await send(admin, proposeWithdrawIx(admin, proposal, await randomAddress(), WITHDRAWAL_AMOUNT)),
            'ArithmeticOverflow',
        );
        assert.isFalse(svm.getAccount(proposal).exists);
    });

    it('Execute fails with NotReady one second before the eta', async () => {
        const destination = await randomAddress();
        const { proposal, eta } = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const executor = await fundedSigner();

        warpTo(eta - 1n);
        assertTimelockError(await send(executor, executeIx(proposal, destination)), TimelockError.NotReady);
        assert.equal(balanceOf(destination), 0n);
    });

    it('Anyone can execute at the eta: the destination gets the amount and the admin gets the proposal rent', async () => {
        const destination = await randomAddress();
        const { proposal, eta } = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const executor = await fundedSigner();
        const vaultBefore = balanceOf(vault);
        const adminBefore = balanceOf(admin.address);
        const proposalRent = balanceOf(proposal);

        warpTo(eta);
        assertSucceeded(await send(executor, executeIx(proposal, destination)));

        assert.equal(balanceOf(destination), WITHDRAWAL_AMOUNT);
        assert.equal(balanceOf(vault), vaultBefore - WITHDRAWAL_AMOUNT);
        assert.equal(balanceOf(admin.address), adminBefore + proposalRent);
        assert.isFalse(svm.getAccount(proposal).exists);

        svm.expireBlockhash();
        assertFailedWith(await send(executor, executeIx(proposal, destination)), 'InvalidAccountOwner');
    });

    it('Execute refuses to send the proposal rent anywhere but the vault admin', async () => {
        const destination = await randomAddress();
        const { proposal, eta } = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const attacker = await fundedSigner();

        warpTo(eta);
        assertFailedWith(
            await send(attacker, executeIx(proposal, destination, { rentRecipient: attacker.address })),
            'IncorrectAuthority',
        );
        assert.isTrue(svm.getAccount(proposal).exists);
    });

    it('A withdrawal to the admin pays both the amount and the proposal rent to the admin', async () => {
        const { proposal, eta } = await proposeWithdrawal(admin.address, WITHDRAWAL_AMOUNT);
        const executor = await fundedSigner();
        const adminBefore = balanceOf(admin.address);
        const proposalRent = balanceOf(proposal);

        warpTo(eta);
        assertSucceeded(await send(executor, executeIx(proposal, admin.address)));
        assert.equal(balanceOf(admin.address), adminBefore + WITHDRAWAL_AMOUNT + proposalRent);
    });

    it('A vault can hold several proposals at once and execute them in any order', async () => {
        const firstDestination = await randomAddress();
        const secondDestination = await randomAddress();
        const first = await proposeWithdrawal(firstDestination, WITHDRAWAL_AMOUNT);
        warpTo(now() + 60n);
        const second = await proposeWithdrawal(secondDestination, 2n * WITHDRAWAL_AMOUNT);
        assert.notEqual(first.proposal, second.proposal);

        warpTo(second.eta);
        assertSucceeded(await send(admin, executeIx(second.proposal, secondDestination)));
        assertSucceeded(await send(admin, executeIx(first.proposal, firstDestination)));

        assert.equal(balanceOf(firstDestination), WITHDRAWAL_AMOUNT);
        assert.equal(balanceOf(secondDestination), 2n * WITHDRAWAL_AMOUNT);
    });

    it('Cancel closes the proposal, refunds its rent to the admin, and it can never execute', async () => {
        const destination = await randomAddress();
        const { proposal, eta } = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const proposalRent = balanceOf(proposal);
        const adminBefore = balanceOf(admin.address);

        assertSucceeded(await send(admin, cancelIx(admin, proposal)));
        const fee = adminBefore + proposalRent - balanceOf(admin.address);
        assert.isTrue(fee > 0n && fee < proposalRent);
        assert.isFalse(svm.getAccount(proposal).exists);

        warpTo(eta);
        assertFailedWith(await send(admin, executeIx(proposal, destination)), 'InvalidAccountOwner');
        assert.equal(balanceOf(destination), 0n);
    });

    it('Execute pays only the proposed destination', async () => {
        const { proposal, eta } = await proposeWithdrawal(await randomAddress(), WITHDRAWAL_AMOUNT);
        const attacker = await fundedSigner();
        const attackerBefore = balanceOf(attacker.address);

        warpTo(eta);
        assertTimelockError(
            await send(attacker, executeIx(proposal, attacker.address)),
            TimelockError.WrongDestination,
        );
        assert.isTrue(balanceOf(attacker.address) < attackerBefore);
    });

    it('Execute refuses to leave the vault below rent exemption', async () => {
        const rentExemptMinimum = svm.minimumBalanceForRentExemption(VAULT_ACCOUNT_SIZE);
        const vaultBalance = balanceOf(vault);
        const destination = await randomAddress();
        const { proposal, eta } = await proposeWithdrawal(destination, vaultBalance - rentExemptMinimum + 1n);

        warpTo(eta);
        assertTimelockError(await send(admin, executeIx(proposal, destination)), TimelockError.BelowRentExemption);
        assert.equal(balanceOf(vault), vaultBalance);
    });

    it('An admin can run several vaults, and a proposal only acts on its own vault', async () => {
        const second = await initializeFundedVault(1n);
        assert.notEqual(second, vault);
        assertFailedWith(
            await send(admin, initializeIx(admin, await vaultAddressFor(admin.address, 2n), DELAY_SECONDS, 3n)),
            'InvalidSeeds',
        );

        const destination = await randomAddress();
        const { proposal, eta } = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        const secondBefore = balanceOf(second);

        warpTo(eta);
        assertTimelockError(
            await send(admin, executeIx(proposal, destination, { vaultAddress: second })),
            TimelockError.WrongVault,
        );
        assertTimelockError(await send(admin, cancelIx(admin, proposal, second)), TimelockError.WrongVault);
        assert.equal(balanceOf(second), secondBefore);
        assert.equal(balanceOf(destination), 0n);

        assertSucceeded(await send(admin, executeIx(proposal, destination)));
        assert.equal(balanceOf(destination), WITHDRAWAL_AMOUNT);
    });

    it('Execute rejects a copied proposal at an address that is not the PDA', async () => {
        const attacker = await fundedSigner();
        const { proposal, eta } = await proposeWithdrawal(attacker.address, WITHDRAWAL_AMOUNT);
        const account = svm.getAccount(proposal);
        assert(account.exists);

        const forged = await randomAddress();
        svm.setAccount({ ...account, address: forged });

        warpTo(eta);
        assertFailedWith(await send(attacker, executeIx(forged, attacker.address)), 'InvalidSeeds');
        assert.isTrue(svm.getAccount(forged).exists);
    });

    it('Propose rejects a copied vault at an address that is not the PDA', async () => {
        const account = svm.getAccount(vault);
        assert(account.exists);
        const forged = await randomAddress();
        svm.setAccount({ ...account, address: forged });

        const [proposal] = await getProgramDerivedAddress({
            programAddress: programId,
            seeds: ['proposal', getAddressEncoder().encode(forged), getU64Encoder().encode(0n)],
        });
        assertFailedWith(
            await send(admin, proposeWithdrawIx(admin, proposal, await randomAddress(), WITHDRAWAL_AMOUNT, forged)),
            'InvalidSeeds',
        );
        assert.isFalse(svm.getAccount(proposal).exists);
    });

    it('Every instruction rejects instruction data of the wrong length', async () => {
        const destination = await randomAddress();
        const { otherAdmin, otherVault } = await uninitializedVault();
        const proposal = await nextProposalAddress();

        const initialize = initializeIx(otherAdmin, otherVault, DELAY_SECONDS);
        const propose = proposeWithdrawIx(admin, proposal, destination, WITHDRAWAL_AMOUNT);
        const setDelay = proposeSetDelayIx(admin, proposal, DELAY_SECONDS);
        for (const [signer, instruction] of [
            [otherAdmin, { ...initialize, data: Uint8Array.of(...initialize.data, 0) }],
            [admin, { ...propose, data: propose.data.subarray(0, 8) }],
            [admin, { ...propose, data: Uint8Array.of(...propose.data, 0) }],
            [admin, { ...setDelay, data: Uint8Array.of(...setDelay.data, 0) }],
        ] as const) {
            assertFailedWith(await send(signer, instruction), 'InvalidInstructionData');
        }
        assert.isFalse(svm.getAccount(otherVault).exists);
        assert.isFalse(svm.getAccount(proposal).exists);

        const { eta } = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        warpTo(eta);
        assertFailedWith(
            await send(admin, { ...executeIx(proposal, destination), data: Uint8Array.of(2, 0) }),
            'InvalidInstructionData',
        );
        assertFailedWith(
            await send(admin, { ...cancelIx(admin, proposal), data: Uint8Array.of(3, 0) }),
            'InvalidInstructionData',
        );
        assert.isTrue(svm.getAccount(proposal).exists);
        assert.equal(balanceOf(destination), 0n);
    });

    it('A delay change waits out the current delay, then applies to the next proposal only', async () => {
        const newDelay = 2n * DELAY_SECONDS;
        const earlyDestination = await randomAddress();
        const early = await proposeWithdrawal(earlyDestination, WITHDRAWAL_AMOUNT);
        const change = await proposeDelayChange(newDelay);
        const executor = await fundedSigner();

        warpTo(change.eta - 1n);
        assertTimelockError(await send(executor, executeIx(change.proposal)), TimelockError.NotReady);
        warpTo(change.eta);
        svm.expireBlockhash();
        assertSucceeded(await send(executor, executeIx(change.proposal)));
        assert.isFalse(svm.getAccount(change.proposal).exists);

        assertSucceeded(await send(executor, executeIx(early.proposal, earlyDestination)));
        assert.equal(balanceOf(earlyDestination), WITHDRAWAL_AMOUNT);

        const destination = await randomAddress();
        const proposal = await nextProposalAddress();
        const proposedAt = now();
        assertSucceeded(await send(admin, proposeWithdrawIx(admin, proposal, destination, WITHDRAWAL_AMOUNT)));
        warpTo(proposedAt + newDelay - 1n);
        assertTimelockError(await send(executor, executeIx(proposal, destination)), TimelockError.NotReady);
        warpTo(proposedAt + newDelay);
        svm.expireBlockhash();
        assertSucceeded(await send(executor, executeIx(proposal, destination)));
        assert.equal(balanceOf(destination), WITHDRAWAL_AMOUNT);
    });

    it('A delay change must stay within 1 second to 30 days', async () => {
        const proposal = await nextProposalAddress();

        assertTimelockError(await send(admin, proposeSetDelayIx(admin, proposal, 0n)), TimelockError.InvalidDelay);
        assertTimelockError(
            await send(admin, proposeSetDelayIx(admin, proposal, MAX_DELAY_SECONDS + 1n)),
            TimelockError.InvalidDelay,
        );
        assert.isFalse(svm.getAccount(proposal).exists);
    });

    it('Execute rejects a proposal with an unknown action type', async () => {
        const destination = await randomAddress();
        const { proposal, eta } = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        overwriteByte(proposal, PROPOSAL_KIND_OFFSET, 2);

        warpTo(eta);
        assertFailedWith(await send(admin, executeIx(proposal, destination)), 'InvalidAccountData');
        assert.equal(balanceOf(destination), 0n);
    });

    it('Every instruction rejects a vault or proposal with the wrong discriminator or version', async () => {
        const destination = await randomAddress();
        const { proposal, eta } = await proposeWithdrawal(destination, WITHDRAWAL_AMOUNT);
        warpTo(eta);

        for (const target of [vault, proposal]) {
            for (const offset of [0, 1]) {
                const original = svm.getAccount(target);
                assert(original.exists);
                overwriteByte(target, offset, 9);
                svm.expireBlockhash();

                assertFailedWith(await send(admin, executeIx(proposal, destination)), 'InvalidAccountData');
                assertFailedWith(await send(admin, cancelIx(admin, proposal)), 'InvalidAccountData');
                svm.setAccount(original);
            }
        }
        overwriteByte(vault, 0, 9);
        assertFailedWith(
            await send(admin, proposeSetDelayIx(admin, await randomAddress(), DELAY_SECONDS)),
            'InvalidAccountData',
        );
        assert.equal(balanceOf(destination), 0n);
    });

    it('Every account must be exactly its expected size', async () => {
        const { proposal, eta } = await proposeWithdrawal(await randomAddress(), WITHDRAWAL_AMOUNT);
        warpTo(eta);

        for (const [target, size] of [
            [vault, VAULT_ACCOUNT_SIZE],
            [proposal, PROPOSAL_ACCOUNT_SIZE],
        ] as const) {
            const original = svm.getAccount(target);
            assert(original.exists);
            svm.setAccount({ ...original, data: Uint8Array.of(...original.data, 0), space: size + 1n });
            svm.expireBlockhash();

            assertFailedWith(await send(admin, cancelIx(admin, proposal)), 'InvalidAccountData');
            svm.setAccount(original);
        }
    });
});
