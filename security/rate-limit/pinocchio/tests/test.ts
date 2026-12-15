import {
    AccountRole,
    type Address,
    appendTransactionMessageInstructions,
    createTransactionMessage,
    generateKeyPairSigner,
    getAddressCodec,
    getAddressEncoder,
    getI64Codec,
    getProgramDerivedAddress,
    getStructCodec,
    getU8Codec,
    getU64Codec,
    getU64Encoder,
    type Instruction,
    type KeyPairSigner,
    lamports,
    pipe,
    setTransactionMessageFeePayerSigner,
    signTransactionMessageWithSigners,
} from '@solana/kit';
import { getCreateAccountInstruction, getTransferSolInstruction, SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM, type TransactionMetadata } from 'litesvm';

const PROGRAM_SO = 'tests/fixtures/rate_limit_pinocchio_program.so';

const VAULT_ACCOUNT_SIZE = 74n;
const LAMPORTS_PER_SOL = 1_000_000_000n;
const CAPACITY = LAMPORTS_PER_SOL;
const WINDOW_SECS = 3_600n;
const START_TS = 1_700_000_000n;
const VAULT_FUNDING = 5n * LAMPORTS_PER_SOL;

const RateLimitError = {
    RateLimited: 0,
    InvalidLimits: 1,
    BelowRentExemption: 2,
    InvalidAmount: 3,
    InvalidDestination: 4,
} as const;

const vaultCodec = getStructCodec([
    ['discriminator', getU8Codec()],
    ['version', getU8Codec()],
    ['admin', getAddressCodec()],
    ['capacity', getU64Codec()],
    ['windowSecs', getU64Codec()],
    ['tokens', getU64Codec()],
    ['carry', getU64Codec()],
    ['lastTs', getI64Codec()],
]);

type SendResult = TransactionMetadata | FailedTransactionMetadata;

describe('Rate limit (Pinocchio)', () => {
    let svm: LiteSVM;
    let programId: Address;
    let admin: KeyPairSigner;
    let feePayer: KeyPairSigner;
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

    async function uninitializedVault() {
        const otherAdmin = await fundedSigner();
        return { otherAdmin, otherVault: await vaultAddressFor(otherAdmin.address) };
    }

    async function send(payer: KeyPairSigner, ...instructions: Instruction[]): Promise<SendResult> {
        svm.expireBlockhash();
        const message = pipe(
            createTransactionMessage({ version: 0 }),
            m => setTransactionMessageFeePayerSigner(payer, m),
            m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
            m => appendTransactionMessageInstructions(instructions, m),
        );
        return svm.sendTransaction(await signTransactionMessageWithSigners(message));
    }

    function assertSucceeded(result: SendResult) {
        if (result instanceof FailedTransactionMetadata) {
            assert.fail(`${result.err()}\n${result.meta().logs().join('\n')}`);
        }
    }

    function assertFailedWith(result: SendResult, error: string, index = 0) {
        assert.instanceOf(result, FailedTransactionMetadata);
        assert.equal(result.err().toString(), `TransactionErrorInstructionError { index: ${index}, error: ${error} }`);
    }

    function assertRateLimitError(result: SendResult, code: number) {
        assertFailedWith(result, `InstructionErrorCustom { code: ${code} }`);
    }

    function initializeIx(signer: KeyPairSigner, vaultAddress: Address, capacity: bigint, windowSecs: bigint, id = 0n) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer },
                { address: vaultAddress, role: AccountRole.WRITABLE },
                { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
            ],
            data: Uint8Array.of(
                0,
                ...getU64Encoder().encode(id),
                ...getU64Encoder().encode(capacity),
                ...getU64Encoder().encode(windowSecs),
            ),
        };
    }

    function withdrawIx(signer: KeyPairSigner, destination: Address, amount: bigint, vaultAddress: Address = vault) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.READONLY_SIGNER as const, signer },
                { address: vaultAddress, role: AccountRole.WRITABLE },
                { address: destination, role: AccountRole.WRITABLE },
            ],
            data: Uint8Array.of(1, ...getU64Encoder().encode(amount)),
        };
    }

    function setLimitsIx(signer: KeyPairSigner, capacity: bigint, windowSecs: bigint, vaultAddress: Address = vault) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.READONLY_SIGNER as const, signer },
                { address: vaultAddress, role: AccountRole.WRITABLE },
            ],
            data: Uint8Array.of(2, ...getU64Encoder().encode(capacity), ...getU64Encoder().encode(windowSecs)),
        };
    }

    function withoutAdminSignature<T extends { accounts: readonly { address: Address }[] }>(instruction: T) {
        const [adminMeta, ...rest] = instruction.accounts;
        return { ...instruction, accounts: [{ address: adminMeta.address, role: AccountRole.WRITABLE }, ...rest] };
    }

    function warpTo(unixTimestamp: bigint) {
        const clock = svm.getClock();
        clock.unixTimestamp = unixTimestamp;
        svm.setClock(clock);
    }

    function warpBy(seconds: bigint) {
        warpTo(svm.getClock().unixTimestamp + seconds);
    }

    function balanceOf(address: Address): bigint {
        return svm.getBalance(address) ?? 0n;
    }

    function readVault(vaultAddress: Address = vault) {
        const account = svm.getAccount(vaultAddress);
        assert(account.exists, 'expected vault to exist');
        assert.equal(account.programAddress, programId);
        return { lamports: account.lamports, ...vaultCodec.decode(account.data) };
    }

    function overwriteByte(address: Address, offset: number, value: number) {
        const account = svm.getAccount(address);
        assert(account.exists, 'expected account to exist');
        const data = new Uint8Array(account.data);
        data[offset] = value;
        svm.setAccount({ ...account, data });
    }

    async function initializeFundedVault(
        id = 0n,
        funding = VAULT_FUNDING,
        capacity = CAPACITY,
        windowSecs = WINDOW_SECS,
    ): Promise<Address> {
        const vaultAddress = await vaultAddressFor(admin.address, id);
        assertSucceeded(await send(feePayer, initializeIx(admin, vaultAddress, capacity, windowSecs, id)));
        if (funding > 0n) {
            assertSucceeded(
                await send(
                    feePayer,
                    getTransferSolInstruction({ source: feePayer, destination: vaultAddress, amount: funding }),
                ),
            );
        }
        return vaultAddress;
    }

    beforeEach(async () => {
        svm = new LiteSVM();
        programId = await randomAddress();
        svm.addProgramFromFile(programId, PROGRAM_SO);
        warpTo(START_TS);

        admin = await fundedSigner();
        feePayer = await fundedSigner();
        vault = await initializeFundedVault();
    });

    it('Initializes with the given limits, header fields, and a full bucket', () => {
        const rent = svm.minimumBalanceForRentExemption(VAULT_ACCOUNT_SIZE);
        const state = readVault();

        assert.equal(state.discriminator, 1);
        assert.equal(state.version, 1);
        assert.equal(state.admin, admin.address);
        assert.equal(state.capacity, CAPACITY);
        assert.equal(state.windowSecs, WINDOW_SECS);
        assert.equal(state.tokens, CAPACITY);
        assert.equal(state.carry, 0n);
        assert.equal(state.lastTs, START_TS);
        assert.equal(state.lamports, rent + VAULT_FUNDING);
    });

    it('Allows initializing a prefunded vault PDA and rejects re-initialization', async () => {
        const { otherAdmin, otherVault } = await uninitializedVault();
        const prefund = LAMPORTS_PER_SOL;
        svm.airdrop(otherVault, lamports(prefund));

        assertSucceeded(await send(feePayer, initializeIx(otherAdmin, otherVault, CAPACITY, WINDOW_SECS)));
        assert.equal(balanceOf(otherVault), prefund);
        assert.equal(readVault(otherVault).admin, otherAdmin.address);

        assertFailedWith(
            await send(feePayer, initializeIx(otherAdmin, otherVault, CAPACITY, WINDOW_SECS)),
            'AccountAlreadyInitialized',
        );
    });

    it('Rejects initialize with invalid limits, missing signature, wrong PDA, or wrong System Program', async () => {
        const { otherAdmin, otherVault } = await uninitializedVault();

        assertRateLimitError(
            await send(feePayer, initializeIx(otherAdmin, otherVault, 0n, WINDOW_SECS)),
            RateLimitError.InvalidLimits,
        );
        assertRateLimitError(
            await send(feePayer, initializeIx(otherAdmin, otherVault, CAPACITY, 0n)),
            RateLimitError.InvalidLimits,
        );

        // Even if the vault is already prefunded so the System Program does not need the admin's signature to pay rent.
        const rent = svm.minimumBalanceForRentExemption(VAULT_ACCOUNT_SIZE);
        svm.airdrop(otherVault, lamports(rent));
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(initializeIx(otherAdmin, otherVault, CAPACITY, WINDOW_SECS))),
            'MissingRequiredSignature',
        );
        const untouched = svm.getAccount(otherVault);
        assert(untouched.exists && untouched.programAddress === SYSTEM_PROGRAM_ADDRESS, 'vault was claimed');

        assertFailedWith(
            await send(
                feePayer,
                initializeIx(otherAdmin, await vaultAddressFor(otherAdmin.address, 1n), CAPACITY, WINDOW_SECS, 0n),
            ),
            'InvalidSeeds',
        );

        const bogusSystem = await randomAddress();
        const init = initializeIx(otherAdmin, otherVault, CAPACITY, WINDOW_SECS);
        assertFailedWith(
            await send(feePayer, {
                ...init,
                accounts: [...init.accounts.slice(0, 2), { address: bogusSystem, role: AccountRole.READONLY }],
            }),
            'IncorrectProgramId',
        );
    });

    it('Allows withdrawing a full bucket at once to a destination or to admin, and nothing more', async () => {
        const destination = await randomAddress();
        const vaultBefore = balanceOf(vault);

        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, CAPACITY)));
        assert.equal(balanceOf(destination), CAPACITY);
        assert.equal(vaultBefore - balanceOf(vault), CAPACITY);
        assert.equal(readVault().tokens, 0n);

        assertRateLimitError(await send(feePayer, withdrawIx(admin, destination, 1n)), RateLimitError.RateLimited);
        assert.equal(balanceOf(vault), vaultBefore - CAPACITY);

        // Admin can also withdraw directly to their own address.
        warpBy(WINDOW_SECS);
        const adminBefore = balanceOf(admin.address);
        assertSucceeded(await send(feePayer, withdrawIx(admin, admin.address, CAPACITY / 2n)));
        assert.equal(balanceOf(admin.address) - adminBefore, CAPACITY / 2n);
        assert.equal(readVault().tokens, CAPACITY / 2n);
    });

    it('Rejects zero withdrawals and withdrawing to the vault itself', async () => {
        const destination = await randomAddress();
        const before = readVault();

        assertRateLimitError(await send(feePayer, withdrawIx(admin, destination, 0n)), RateLimitError.InvalidAmount);
        assertRateLimitError(await send(feePayer, withdrawIx(admin, vault, 1n)), RateLimitError.InvalidDestination);
        assert.deepEqual(readVault(), before);
    });

    it('Refills proportionally to elapsed time and keeps fractional carry across frequent withdrawals', async () => {
        const destination = await randomAddress();
        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, CAPACITY)));

        warpBy(WINDOW_SECS / 2n);
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, destination, CAPACITY / 2n + 1n)),
            RateLimitError.RateLimited,
        );
        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, CAPACITY / 2n)));
        assert.equal(readVault().tokens, 0n);

        // 1_000_000_000 / 3_600 = 277_777 remainder 2_800 per second.
        // Without carry, 3 one-second withdrawals would drop 3 * 2_800 / 3_600 = 2 tokens.
        for (let i = 0; i < 3; i++) {
            warpBy(1n);
            assertSucceeded(await send(feePayer, withdrawIx(admin, destination, 1n)));
        }
        assert.equal(readVault().tokens, (CAPACITY * 3n) / WINDOW_SECS - 3n);
        assert.equal(readVault().carry, (CAPACITY * 3n) % WINDOW_SECS);
    });

    it('Caps refill at capacity after a long idle period and ignores backward or unchanged clocks', async () => {
        const destination = await randomAddress();
        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, CAPACITY)));

        warpBy(2n * WINDOW_SECS);
        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, CAPACITY)));
        assert.equal(readVault().carry, 0n);
        assertRateLimitError(await send(feePayer, withdrawIx(admin, destination, 1n)), RateLimitError.RateLimited);

        // Moving the clock backward does not refill or move lastTs backward.
        const tsBefore = readVault().lastTs;
        warpTo(tsBefore - 100n);
        assertRateLimitError(await send(feePayer, withdrawIx(admin, destination, 1n)), RateLimitError.RateLimited);
        assert.equal(readVault().lastTs, tsBefore);
    });

    it('Handles u64::MAX capacity and huge elapsed time without overflow', async () => {
        const maxU64 = (1n << 64n) - 1n;
        const hugeVault = await initializeFundedVault(99n, 2n * LAMPORTS_PER_SOL, maxU64, 1n);
        const destination = await randomAddress();

        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, LAMPORTS_PER_SOL, hugeVault)));
        warpBy(10_000_000_000n);
        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, LAMPORTS_PER_SOL, hugeVault)));
        assert.equal(readVault(hugeVault).tokens, maxU64 - LAMPORTS_PER_SOL);
    });

    it('set_limits refills under old limits, clamps on lower capacity, resets carry, and avoids retroactive refill', async () => {
        const destination = await randomAddress();
        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, CAPACITY)));

        // Advance half a window + 1s so tokens and carry are both nonzero under old limits.
        warpBy(WINDOW_SECS / 2n + 1n);
        const expectedBeforeClamp = (CAPACITY * (WINDOW_SECS / 2n + 1n)) / WINDOW_SECS;

        // Raising capacity keeps the refilled tokens under the old limits and clears carry.
        const higher = 2n * CAPACITY;
        assertSucceeded(await send(feePayer, setLimitsIx(admin, higher, WINDOW_SECS)));
        let state = readVault();
        assert.equal(state.capacity, higher);
        assert.equal(state.tokens, expectedBeforeClamp);
        assert.equal(state.carry, 0n);

        // Lowering capacity clamps tokens already in the bucket.
        const lower = CAPACITY / 4n;
        assertSucceeded(await send(feePayer, setLimitsIx(admin, lower, WINDOW_SECS)));
        state = readVault();
        assert.equal(state.capacity, lower);
        assert.equal(state.tokens, lower);
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, destination, lower + 1n)),
            RateLimitError.RateLimited,
        );

        // Advancing while full and then raising capacity does not retroactively fill from the idle period.
        warpBy(WINDOW_SECS);
        assertSucceeded(await send(feePayer, setLimitsIx(admin, CAPACITY, WINDOW_SECS)));
        state = readVault();
        assert.equal(state.tokens, lower);
        assert.equal(state.lastTs, svm.getClock().unixTimestamp);

        // Zero limits are rejected without mutating state.
        assertRateLimitError(await send(feePayer, setLimitsIx(admin, 0n, WINDOW_SECS)), RateLimitError.InvalidLimits);
        assertRateLimitError(await send(feePayer, setLimitsIx(admin, CAPACITY, 0n)), RateLimitError.InvalidLimits);
        assert.deepEqual(readVault(), state);
    });

    it('Rejects withdraw and set_limits without admin signature or from wrong authority', async () => {
        const impostor = await fundedSigner();
        const destination = await randomAddress();
        const before = readVault();

        assertFailedWith(await send(feePayer, withdrawIx(impostor, destination, 1n)), 'IncorrectAuthority');
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(withdrawIx(admin, destination, 1n))),
            'MissingRequiredSignature',
        );
        assertFailedWith(await send(feePayer, setLimitsIx(impostor, CAPACITY * 2n, WINDOW_SECS)), 'IncorrectAuthority');
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(setLimitsIx(admin, CAPACITY * 2n, WINDOW_SECS))),
            'MissingRequiredSignature',
        );
        assert.deepEqual(readVault(), before);
    });

    it('Keeps the vault rent-exempt and allows draining down to exact rent exemption', async () => {
        const deposit = CAPACITY / 2n;
        const smallVault = await initializeFundedVault(1n, deposit);
        const rent = svm.minimumBalanceForRentExemption(VAULT_ACCOUNT_SIZE);
        const destination = await randomAddress();

        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, destination, deposit + 1n, smallVault)),
            RateLimitError.BelowRentExemption,
        );
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, destination, deposit + rent + 1n, smallVault)),
            RateLimitError.BelowRentExemption,
        );
        assert.equal(balanceOf(smallVault), rent + deposit);

        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, deposit, smallVault)));
        assert.equal(balanceOf(smallVault), rent);
        assert.equal(balanceOf(destination), deposit);
    });

    it('An admin can run several vaults with independent rate limits', async () => {
        const second = await initializeFundedVault(1n, VAULT_FUNDING, CAPACITY / 2n, WINDOW_SECS);
        const destination = await randomAddress();
        assert.notEqual(second, vault);

        // Drain the first vault's bucket completely; the second vault is unaffected.
        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, CAPACITY, vault)));
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, destination, 1n, vault)),
            RateLimitError.RateLimited,
        );

        assertSucceeded(await send(feePayer, withdrawIx(admin, destination, CAPACITY / 2n, second)));
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, destination, 1n, second)),
            RateLimitError.RateLimited,
        );
    });

    it('Rejects uninitialized program-owned accounts and accounts owned by another program', async () => {
        const attacker = await fundedSigner();
        const fakeVault = await generateKeyPairSigner();
        const destination = await randomAddress();

        assertSucceeded(
            await send(
                attacker,
                getCreateAccountInstruction({
                    payer: attacker,
                    newAccount: fakeVault,
                    lamports: svm.minimumBalanceForRentExemption(VAULT_ACCOUNT_SIZE) + LAMPORTS_PER_SOL,
                    space: VAULT_ACCOUNT_SIZE,
                    programAddress: programId,
                }),
            ),
        );

        assertFailedWith(
            await send(feePayer, withdrawIx(admin, destination, 1n, fakeVault.address)),
            'InvalidAccountData',
        );
        assertFailedWith(
            await send(feePayer, setLimitsIx(admin, CAPACITY, WINDOW_SECS, fakeVault.address)),
            'InvalidAccountData',
        );

        const systemOwned = await randomAddress();
        assertFailedWith(await send(feePayer, withdrawIx(admin, destination, 1n, systemOwned)), 'InvalidAccountOwner');
        assertFailedWith(
            await send(feePayer, setLimitsIx(admin, CAPACITY, WINDOW_SECS, systemOwned)),
            'InvalidAccountOwner',
        );
    });

    it('Rejects wrong discriminator, wrong version, and wrong account size', async () => {
        const destination = await randomAddress();
        const original = svm.getAccount(vault);
        assert(original.exists);

        for (const offset of [0, 1]) {
            overwriteByte(vault, offset, 9);
            assertFailedWith(await send(feePayer, withdrawIx(admin, destination, 1n)), 'InvalidAccountData');
            assertFailedWith(await send(feePayer, setLimitsIx(admin, CAPACITY, WINDOW_SECS)), 'InvalidAccountData');
            svm.setAccount(original);
        }

        for (const [data, space] of [
            [Uint8Array.of(...original.data, 0), VAULT_ACCOUNT_SIZE + 1n],
            [original.data.subarray(0, original.data.length - 1), VAULT_ACCOUNT_SIZE - 1n],
        ] as const) {
            svm.setAccount({ ...original, data, space });
            assertFailedWith(await send(feePayer, withdrawIx(admin, destination, 1n)), 'InvalidAccountData');
            assertFailedWith(await send(feePayer, setLimitsIx(admin, CAPACITY, WINDOW_SECS)), 'InvalidAccountData');
        }
        svm.setAccount(original);
    });

    it('Rejects instruction data of the wrong length or unknown discriminator', async () => {
        const { otherAdmin, otherVault } = await uninitializedVault();
        const destination = await randomAddress();

        const init = initializeIx(otherAdmin, otherVault, CAPACITY, WINDOW_SECS);
        const wd = withdrawIx(admin, destination, 1n);
        const limits = setLimitsIx(admin, CAPACITY, WINDOW_SECS);

        for (const instruction of [
            { ...init, data: Uint8Array.of() },
            { ...init, data: Uint8Array.of(99) },
            { ...init, data: init.data.subarray(0, init.data.length - 1) },
            { ...init, data: Uint8Array.of(...init.data, 0) },
            { ...wd, data: wd.data.subarray(0, wd.data.length - 1) },
            { ...wd, data: Uint8Array.of(...wd.data, 0) },
            { ...limits, data: limits.data.subarray(0, limits.data.length - 1) },
            { ...limits, data: Uint8Array.of(...limits.data, 0) },
        ]) {
            assertFailedWith(await send(feePayer, instruction), 'InvalidInstructionData');
        }
        assert.isFalse(svm.getAccount(otherVault).exists);
        assert.equal(balanceOf(destination), 0n);
    });

    it('Rejects missing and trailing accounts on every instruction', async () => {
        const { otherAdmin, otherVault } = await uninitializedVault();
        const destination = await randomAddress();
        const extra = { address: await randomAddress(), role: AccountRole.READONLY };

        const init = initializeIx(otherAdmin, otherVault, CAPACITY, WINDOW_SECS);
        const wd = withdrawIx(admin, destination, 1n);
        const limits = setLimitsIx(admin, CAPACITY, WINDOW_SECS);

        for (const instruction of [init, wd, limits]) {
            assertFailedWith(
                await send(feePayer, { ...instruction, accounts: instruction.accounts.slice(0, -1) }),
                'NotEnoughAccountKeys',
            );
            assertFailedWith(
                await send(feePayer, { ...instruction, accounts: [...instruction.accounts, extra] }),
                'InvalidArgument',
            );
        }
        assert.isFalse(svm.getAccount(otherVault).exists);
        assert.equal(balanceOf(destination), 0n);
    });
});
