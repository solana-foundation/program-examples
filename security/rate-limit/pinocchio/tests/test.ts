import {
    AccountRole,
    type Address,
    appendTransactionMessageInstructions,
    createTransactionMessage,
    generateKeyPairSigner,
    getAddressCodec,
    getAddressEncoder,
    getArrayCodec,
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
import { getCreateAccountInstruction, SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import {
    ASSOCIATED_TOKEN_PROGRAM_ADDRESS,
    findAssociatedTokenPda,
    getCreateAssociatedTokenIdempotentInstruction,
    getInitializeAccount3Instruction,
    getInitializeMint2Instruction,
    getMintSize,
    getMintToInstruction,
    getTokenDecoder,
    getTokenSize,
    TOKEN_PROGRAM_ADDRESS,
} from '@solana-program/token';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM, type TransactionMetadata } from 'litesvm';

const PROGRAM_SO = 'tests/fixtures/rate_limit_pinocchio_program.so';

const VAULT_ACCOUNT_SIZE = 149n;
const LAMPORTS_PER_SOL = 1_000_000_000n;
const TOKEN_UNIT = 1_000_000n; // 6 decimals
const BURST_CAP = 100n * TOKEN_UNIT;
const BURST_WINDOW = 60n;
const DAILY_CAP = 300n * TOKEN_UNIT;
const DAILY_WINDOW = 3_600n;
const START_TS = 1_700_000_000n;
const VAULT_FUNDING = 1_000n * TOKEN_UNIT;

const RateLimitError = {
    RateLimited: 0,
    InvalidLimits: 1,
    InvalidAmount: 2,
    InvalidDestination: 3,
} as const;

const BucketKind = {
    Amount: 0,
    Count: 1,
} as const;

type BucketLimit = readonly [number, bigint, bigint];
type BucketLimits = readonly [BucketLimit, BucketLimit];

const DEFAULT_LIMITS: BucketLimits = [
    [BucketKind.Amount, BURST_CAP, BURST_WINDOW],
    [BucketKind.Amount, DAILY_CAP, DAILY_WINDOW],
];

const bucketCodec = getStructCodec([
    ['kind', getU8Codec()],
    ['capacity', getU64Codec()],
    ['windowSecs', getU64Codec()],
    ['available', getU64Codec()],
    ['carry', getU64Codec()],
]);

const vaultCodec = getStructCodec([
    ['discriminator', getU8Codec()],
    ['version', getU8Codec()],
    ['bump', getU8Codec()],
    ['id', getU64Codec()],
    ['admin', getAddressCodec()],
    ['mint', getAddressCodec()],
    ['lastUpdate', getI64Codec()],
    ['buckets', getArrayCodec(bucketCodec, { size: 2 })],
]);

type SendResult = TransactionMetadata | FailedTransactionMetadata;

describe('Rate limit (Pinocchio)', () => {
    let svm: LiteSVM;
    let programId: Address;
    let admin: KeyPairSigner;
    let feePayer: KeyPairSigner;
    let mint: Address;
    let vault: Address;
    let vaultAta: Address;

    async function fundedSigner(): Promise<KeyPairSigner> {
        const signer = await generateKeyPairSigner();
        svm.airdrop(signer.address, lamports(20n * LAMPORTS_PER_SOL));
        return signer;
    }

    async function randomAddress(): Promise<Address> {
        return (await generateKeyPairSigner()).address;
    }

    async function vaultPdaFor(owner: Address, id = 0n): Promise<readonly [Address, number]> {
        return getProgramDerivedAddress({
            programAddress: programId,
            seeds: ['vault', getAddressEncoder().encode(owner), getU64Encoder().encode(id)],
        });
    }

    async function ataFor(owner: Address, tokenMint: Address = mint): Promise<Address> {
        const [address] = await findAssociatedTokenPda({
            mint: tokenMint,
            owner,
            tokenProgram: TOKEN_PROGRAM_ADDRESS,
        });
        return address;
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

    async function createMint(decimals = 6): Promise<Address> {
        const mintKeypair = await generateKeyPairSigner();
        assertSucceeded(
            await send(
                feePayer,
                getCreateAccountInstruction({
                    payer: feePayer,
                    newAccount: mintKeypair,
                    lamports: svm.minimumBalanceForRentExemption(BigInt(getMintSize())),
                    space: getMintSize(),
                    programAddress: TOKEN_PROGRAM_ADDRESS,
                }),
                getInitializeMint2Instruction({
                    mint: mintKeypair.address,
                    decimals,
                    mintAuthority: feePayer.address,
                }),
            ),
        );
        return mintKeypair.address;
    }

    async function createTokenAccount(owner: Address, tokenMint: Address = mint): Promise<Address> {
        const ata = await ataFor(owner, tokenMint);
        assertSucceeded(
            await send(
                feePayer,
                getCreateAssociatedTokenIdempotentInstruction({
                    payer: feePayer,
                    ata,
                    owner,
                    mint: tokenMint,
                }),
            ),
        );
        return ata;
    }

    async function mintTo(tokenAccount: Address, amount: bigint, tokenMint: Address = mint) {
        assertSucceeded(
            await send(
                feePayer,
                getMintToInstruction({
                    mint: tokenMint,
                    token: tokenAccount,
                    mintAuthority: feePayer,
                    amount,
                }),
            ),
        );
    }

    function encodeLimits(limits: BucketLimits): Uint8Array {
        const [[k0, c0, w0], [k1, c1, w1]] = limits;
        return Uint8Array.of(
            k0,
            ...getU64Encoder().encode(c0),
            ...getU64Encoder().encode(w0),
            k1,
            ...getU64Encoder().encode(c1),
            ...getU64Encoder().encode(w1),
        );
    }

    function initializeIx(
        signer: KeyPairSigner,
        vaultAddress: Address,
        vaultTokenAccount: Address,
        limits: BucketLimits = DEFAULT_LIMITS,
        id = 0n,
        tokenMint: Address = mint,
    ) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer },
                { address: vaultAddress, role: AccountRole.WRITABLE },
                { address: tokenMint, role: AccountRole.READONLY },
                { address: vaultTokenAccount, role: AccountRole.WRITABLE },
                { address: TOKEN_PROGRAM_ADDRESS, role: AccountRole.READONLY },
                { address: ASSOCIATED_TOKEN_PROGRAM_ADDRESS, role: AccountRole.READONLY },
                { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
            ],
            data: Uint8Array.of(0, ...getU64Encoder().encode(id), ...encodeLimits(limits)),
        };
    }

    function withdrawIx(
        signer: KeyPairSigner,
        destinationAta: Address,
        amount: bigint,
        vaultAddress: Address = vault,
        sourceAta: Address = vaultAta,
    ) {
        return {
            programAddress: programId,
            accounts: [
                { address: signer.address, role: AccountRole.READONLY_SIGNER as const, signer },
                { address: vaultAddress, role: AccountRole.WRITABLE },
                { address: sourceAta, role: AccountRole.WRITABLE },
                { address: destinationAta, role: AccountRole.WRITABLE },
                { address: TOKEN_PROGRAM_ADDRESS, role: AccountRole.READONLY },
            ],
            data: Uint8Array.of(1, ...getU64Encoder().encode(amount)),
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

    function tokenBalanceOf(tokenAccount: Address): bigint {
        const account = svm.getAccount(tokenAccount);
        assert(account.exists, 'expected token account to exist');
        return getTokenDecoder().decode(account.data).amount;
    }

    function readVault(vaultAddress: Address = vault) {
        const account = svm.getAccount(vaultAddress);
        assert(account.exists, 'expected vault to exist');
        assert.equal(account.programAddress, programId);
        return vaultCodec.decode(account.data);
    }

    function overwriteByte(address: Address, offset: number, value: number) {
        const account = svm.getAccount(address);
        assert(account.exists, 'expected account to exist');
        const data = new Uint8Array(account.data);
        data[offset] = value;
        svm.setAccount({ ...account, data });
    }

    async function uninitializedVault() {
        const otherAdmin = await fundedSigner();
        const [otherVault] = await vaultPdaFor(otherAdmin.address);
        const otherAta = await ataFor(otherVault);
        return { otherAdmin, otherVault, otherAta };
    }

    async function initializeFundedVault(
        id = 0n,
        funding = VAULT_FUNDING,
        limits: BucketLimits = DEFAULT_LIMITS,
        tokenMint: Address = mint,
    ) {
        const [vaultAddress] = await vaultPdaFor(admin.address, id);
        const ata = await ataFor(vaultAddress, tokenMint);
        assertSucceeded(await send(feePayer, initializeIx(admin, vaultAddress, ata, limits, id, tokenMint)));
        if (funding > 0n) {
            await mintTo(ata, funding, tokenMint);
        }
        return { vaultAddress, ata };
    }

    beforeEach(async () => {
        svm = new LiteSVM();
        programId = await randomAddress();
        svm.addProgramFromFile(programId, PROGRAM_SO);
        warpTo(START_TS);

        admin = await fundedSigner();
        feePayer = await fundedSigner();
        mint = await createMint();
        ({ vaultAddress: vault, ata: vaultAta } = await initializeFundedVault());
    });

    it('Initializes vault header, ATA, and both inline buckets full', async () => {
        const [, expectedBump] = await vaultPdaFor(admin.address, 0n);
        const state = readVault();

        assert.equal(state.discriminator, 1);
        assert.equal(state.version, 1);
        assert.equal(state.bump, expectedBump);
        assert.equal(state.id, 0n);
        assert.equal(state.admin, admin.address);
        assert.equal(state.mint, mint);
        assert.equal(state.lastUpdate, START_TS);
        assert.deepEqual(state.buckets, [
            { kind: BucketKind.Amount, capacity: BURST_CAP, windowSecs: BURST_WINDOW, available: BURST_CAP, carry: 0n },
            { kind: BucketKind.Amount, capacity: DAILY_CAP, windowSecs: DAILY_WINDOW, available: DAILY_CAP, carry: 0n },
        ]);
        assert.equal(tokenBalanceOf(vaultAta), VAULT_FUNDING);
    });

    it('Allows initializing a prefunded vault PDA with pre-created ATA and rejects re-initialization', async () => {
        const { otherAdmin, otherVault, otherAta } = await uninitializedVault();
        svm.airdrop(otherVault, lamports(LAMPORTS_PER_SOL));
        await createTokenAccount(otherVault);
        await mintTo(otherAta, 50n * TOKEN_UNIT);

        assertSucceeded(await send(feePayer, initializeIx(otherAdmin, otherVault, otherAta)));
        assert.equal(tokenBalanceOf(otherAta), 50n * TOKEN_UNIT);
        assert.equal(readVault(otherVault).admin, otherAdmin.address);

        assertFailedWith(
            await send(feePayer, initializeIx(otherAdmin, otherVault, otherAta)),
            'AccountAlreadyInitialized',
        );
    });

    it('Rejects initialize with invalid limits, missing signature, wrong PDA/ATA/mint, or wrong program IDs', async () => {
        const { otherAdmin, otherVault, otherAta } = await uninitializedVault();

        for (const badLimits of [
            [
                [BucketKind.Amount, 0n, BURST_WINDOW],
                [BucketKind.Amount, DAILY_CAP, DAILY_WINDOW],
            ],
            [
                [BucketKind.Amount, BURST_CAP, 0n],
                [BucketKind.Amount, DAILY_CAP, DAILY_WINDOW],
            ],
            [
                [BucketKind.Amount, BURST_CAP, BURST_WINDOW],
                [BucketKind.Count, 0n, DAILY_WINDOW],
            ],
            [
                [BucketKind.Amount, BURST_CAP, BURST_WINDOW],
                [BucketKind.Count, 5n, 0n],
            ],
        ] as const) {
            assertRateLimitError(
                await send(feePayer, initializeIx(otherAdmin, otherVault, otherAta, badLimits)),
                RateLimitError.InvalidLimits,
            );
        }

        // Unknown bucket kind byte is rejected.
        for (const badKindLimits of [
            [
                [2, BURST_CAP, BURST_WINDOW],
                [BucketKind.Amount, DAILY_CAP, DAILY_WINDOW],
            ],
            [
                [BucketKind.Amount, BURST_CAP, BURST_WINDOW],
                [99, DAILY_CAP, DAILY_WINDOW],
            ],
        ] as const) {
            assertFailedWith(
                await send(feePayer, initializeIx(otherAdmin, otherVault, otherAta, badKindLimits)),
                'InvalidInstructionData',
            );
        }

        const rent = svm.minimumBalanceForRentExemption(VAULT_ACCOUNT_SIZE);
        svm.airdrop(otherVault, lamports(rent));
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(initializeIx(otherAdmin, otherVault, otherAta))),
            'MissingRequiredSignature',
        );

        const [wrongVault] = await vaultPdaFor(otherAdmin.address, 1n);
        assertFailedWith(
            await send(feePayer, initializeIx(otherAdmin, wrongVault, otherAta, DEFAULT_LIMITS, 0n)),
            'InvalidSeeds',
        );

        // Uninitialized mint account is rejected.
        const uninitMint = await generateKeyPairSigner();
        assertSucceeded(
            await send(
                feePayer,
                getCreateAccountInstruction({
                    payer: feePayer,
                    newAccount: uninitMint,
                    lamports: svm.minimumBalanceForRentExemption(BigInt(getMintSize())),
                    space: getMintSize(),
                    programAddress: TOKEN_PROGRAM_ADDRESS,
                }),
            ),
        );
        assertFailedWith(
            await send(
                feePayer,
                initializeIx(
                    otherAdmin,
                    otherVault,
                    await ataFor(otherVault, uninitMint.address),
                    DEFAULT_LIMITS,
                    0n,
                    uninitMint.address,
                ),
            ),
            'InvalidAccountData',
        );

        // Wrong ATA address is rejected by the Associated Token Program.
        const wrongAta = await randomAddress();
        assertFailedWith(await send(feePayer, initializeIx(otherAdmin, otherVault, wrongAta)), 'InvalidSeeds');

        // Wrong Token, ATA, or System program IDs are rejected.
        const bogusProgram = await randomAddress();
        const baseInit = initializeIx(otherAdmin, otherVault, otherAta);
        for (const programIndex of [4, 5, 6]) {
            const accounts = baseInit.accounts.map((acc, i) =>
                i === programIndex ? { address: bogusProgram, role: AccountRole.READONLY } : acc,
            );
            assertFailedWith(await send(feePayer, { ...baseInit, accounts }), 'IncorrectProgramId');
        }
    });

    it('Enforces both burst and sustained buckets on every withdrawal', async () => {
        const dest = await createTokenAccount(await randomAddress());

        // Burst bucket caps a single withdrawal at 100 even though sustained has 300.
        assertRateLimitError(await send(feePayer, withdrawIx(admin, dest, BURST_CAP + 1n)), RateLimitError.RateLimited);
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, BURST_CAP)));
        assert.equal(tokenBalanceOf(dest), BURST_CAP);
        assert.equal(readVault().buckets[0].available, 0n);
        assert.equal(readVault().buckets[1].available, DAILY_CAP - BURST_CAP);

        // After 60s, burst refills to 100, sustained is 205 -> second 100 succeeds (sustained -> 105).
        warpBy(BURST_WINDOW);
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, BURST_CAP)));

        // After another 60s, burst refills to 100, sustained is 110 -> third 100 succeeds (sustained -> 10).
        warpBy(BURST_WINDOW);
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, BURST_CAP)));
        assert.equal(readVault().buckets[0].available, 0n);
        assert.equal(readVault().buckets[1].available, 10n * TOKEN_UNIT);

        // After another 60s, burst is full (100) again, but sustained only has 15 -> 20 is blocked by bucket 1.
        warpBy(BURST_WINDOW);
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, dest, 20n * TOKEN_UNIT)),
            RateLimitError.RateLimited,
        );
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, 15n * TOKEN_UNIT)));
        assert.equal(readVault().buckets[0].available, 85n * TOKEN_UNIT);
        assert.equal(readVault().buckets[1].available, 0n);
        assert.equal(tokenBalanceOf(dest), 315n * TOKEN_UNIT);
    });

    it('Enforces Count buckets (call cap and capacity=1 cooldown) alongside Amount buckets', async () => {
        const dest = await createTokenAccount(await randomAddress());

        // Mixed vault: Amount cap (100 tokens / 60s) + Count cap (2 withdrawals / 60s).
        const { vaultAddress: countedVault, ata: countedAta } = await initializeFundedVault(20n, VAULT_FUNDING, [
            [BucketKind.Amount, BURST_CAP, 60n],
            [BucketKind.Count, 2n, 60n],
        ]);

        // Two small withdrawals exhaust the Count bucket even though 98 tokens remain in Amount.
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, countedVault, countedAta)));
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, countedVault, countedAta)));
        assert.equal(readVault(countedVault).buckets[0].available, BURST_CAP - 2n * TOKEN_UNIT);
        assert.equal(readVault(countedVault).buckets[1].available, 0n);

        // Third withdrawal is blocked by Count bucket until 30s pass (refilling 1 call).
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, countedVault, countedAta)),
            RateLimitError.RateLimited,
        );
        warpBy(29n);
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, countedVault, countedAta)),
            RateLimitError.RateLimited,
        );
        warpBy(1n);
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, countedVault, countedAta)));
        assert.equal(readVault(countedVault).buckets[1].available, 0n);

        // Cooldown vault: Amount cap (100 tokens / 60s) + Count(1, 60s) cooldown.
        const { vaultAddress: cooldownVault, ata: cooldownAta } = await initializeFundedVault(21n, VAULT_FUNDING, [
            [BucketKind.Amount, BURST_CAP, 60n],
            [BucketKind.Count, 1n, 60n],
        ]);

        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, cooldownVault, cooldownAta)));
        warpBy(59n);
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, cooldownVault, cooldownAta)),
            RateLimitError.RateLimited,
        );
        // Idle past cooldown (120s total) caps Count at 1 with carry=0, so the next call still waits a full 60s.
        warpBy(61n);
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, cooldownVault, cooldownAta)));
        assert.equal(readVault(cooldownVault).buckets[1].available, 0n);
        assert.equal(readVault(cooldownVault).buckets[1].carry, 0n);
        warpBy(59n);
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, cooldownVault, cooldownAta)),
            RateLimitError.RateLimited,
        );
    });

    it('Rejects zero withdrawals and withdrawing to the vault ATA itself', async () => {
        const dest = await createTokenAccount(await randomAddress());
        const before = readVault();

        assertRateLimitError(await send(feePayer, withdrawIx(admin, dest, 0n)), RateLimitError.InvalidAmount);
        assertRateLimitError(await send(feePayer, withdrawIx(admin, vaultAta, 1n)), RateLimitError.InvalidDestination);
        assert.deepEqual(readVault(), before);
    });

    it('Refills proportionally and keeps fractional carry across frequent withdrawals on both buckets', async () => {
        const cap0 = 1_000_000_000n;
        const win0 = 3_600n;
        const cap1 = 5_000_000_000n;
        const win1 = 7_200n;
        const { vaultAddress: v, ata } = await initializeFundedVault(5n, 10_000_000_000n, [
            [BucketKind.Amount, cap0, win0],
            [BucketKind.Amount, cap1, win1],
        ]);
        const dest = await createTokenAccount(await randomAddress());

        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, cap0, v, ata)));

        for (let i = 0; i < 3; i++) {
            warpBy(1n);
            assertSucceeded(await send(feePayer, withdrawIx(admin, dest, 1n, v, ata)));
        }

        const state = readVault(v);
        assert.equal(state.buckets[0].available, (cap0 * 3n) / win0 - 3n);
        assert.equal(state.buckets[0].carry, (cap0 * 3n) % win0);
        assert.equal(state.buckets[1].available, cap1 - cap0 + (cap1 * 3n) / win1 - 3n);
        assert.equal(state.buckets[1].carry, (cap1 * 3n) % win1);

        warpBy(2n * win1 + 1n);
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, 1n, v, ata)));
        const refilled = readVault(v);
        assert.equal(refilled.buckets[0].available, cap0 - 1n);
        assert.equal(refilled.buckets[0].carry, 0n);
        assert.equal(refilled.buckets[1].available, cap1 - 1n);
        assert.equal(refilled.buckets[1].carry, 0n);
    });

    it('Caps refill at capacity after a long idle period and ignores backward clocks', async () => {
        const dest = await createTokenAccount(await randomAddress());
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, BURST_CAP)));

        warpBy(2n * DAILY_WINDOW);
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, BURST_CAP)));
        const state = readVault();
        assert.equal(state.buckets[0].available, 0n);
        assert.equal(state.buckets[0].carry, 0n);
        assert.equal(state.buckets[1].available, DAILY_CAP - BURST_CAP);
        assert.equal(state.buckets[1].carry, 0n);

        const tsBefore = state.lastUpdate;
        warpTo(tsBefore - 100n);
        assertRateLimitError(await send(feePayer, withdrawIx(admin, dest, 1n)), RateLimitError.RateLimited);
        assert.equal(readVault().lastUpdate, tsBefore);
    });

    it('Handles u64::MAX capacity and huge elapsed time without overflow', async () => {
        const maxU64 = (1n << 64n) - 1n;
        const { vaultAddress: hugeVault, ata: hugeAta } = await initializeFundedVault(99n, 10n * TOKEN_UNIT, [
            [BucketKind.Amount, maxU64, 1n],
            [BucketKind.Amount, maxU64, 1n],
        ]);
        const dest = await createTokenAccount(await randomAddress());

        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, hugeVault, hugeAta)));
        warpBy(10_000_000_000n);
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, TOKEN_UNIT, hugeVault, hugeAta)));
        assert.equal(readVault(hugeVault).buckets[0].available, maxU64 - TOKEN_UNIT);
        assert.equal(readVault(hugeVault).buckets[1].available, maxU64 - TOKEN_UNIT);
    });

    it('Allows draining SPL tokens down to 0 and rejects over-balance, wrong vault ATA, wrong mint, or wrong token program', async () => {
        const deposit = 40n * TOKEN_UNIT;
        const { vaultAddress: smallVault, ata: smallAta } = await initializeFundedVault(1n, deposit);
        const dest = await createTokenAccount(await randomAddress());

        // Over-balance withdrawal fails inside SPL Token (InsufficientFunds = custom error 1).
        assertFailedWith(
            await send(feePayer, withdrawIx(admin, dest, deposit + 1n, smallVault, smallAta)),
            'InstructionErrorCustom { code: 1 }',
        );
        assert.equal(tokenBalanceOf(smallAta), deposit);

        // Full drain to 0 succeeds with no rent-exemption complication.
        assertSucceeded(await send(feePayer, withdrawIx(admin, dest, deposit, smallVault, smallAta)));
        assert.equal(tokenBalanceOf(smallAta), 0n);
        assert.equal(tokenBalanceOf(dest), deposit);

        // Passing another vault's ATA is rejected.
        assertFailedWith(await send(feePayer, withdrawIx(admin, dest, 1n, vault, smallAta)), 'InvalidAccountData');

        // A non-ATA token account of the same mint owned by this vault PDA is also rejected.
        const nonAtaAccount = await generateKeyPairSigner();
        const tokenSpace = BigInt(getTokenSize());
        assertSucceeded(
            await send(
                feePayer,
                getCreateAccountInstruction({
                    payer: feePayer,
                    newAccount: nonAtaAccount,
                    lamports: svm.minimumBalanceForRentExemption(tokenSpace),
                    space: tokenSpace,
                    programAddress: TOKEN_PROGRAM_ADDRESS,
                }),
                getInitializeAccount3Instruction({
                    account: nonAtaAccount.address,
                    mint,
                    owner: vault,
                }),
            ),
        );
        await mintTo(nonAtaAccount.address, 10n * TOKEN_UNIT);
        assertFailedWith(
            await send(feePayer, withdrawIx(admin, dest, 1n, vault, nonAtaAccount.address)),
            'InvalidAccountData',
        );

        // A token account for a different mint owned by this vault PDA is also rejected.
        const otherMint = await createMint();
        const wrongMintVaultAta = await createTokenAccount(vault, otherMint);
        await mintTo(wrongMintVaultAta, 10n * TOKEN_UNIT, otherMint);
        const wrongMintDest = await createTokenAccount(await randomAddress(), otherMint);
        assertFailedWith(
            await send(feePayer, withdrawIx(admin, wrongMintDest, 1n, vault, wrongMintVaultAta)),
            'InvalidAccountData',
        );

        // Destination ATA for a different mint is rejected by SPL Token (MintMismatch = custom error 3).
        assertFailedWith(
            await send(feePayer, withdrawIx(admin, wrongMintDest, 1n)),
            'InstructionErrorCustom { code: 3 }',
        );

        // Wrong token program is rejected.
        const wd = withdrawIx(admin, dest, 1n);
        assertFailedWith(
            await send(feePayer, {
                ...wd,
                accounts: [...wd.accounts.slice(0, 4), { address: await randomAddress(), role: AccountRole.READONLY }],
            }),
            'IncorrectProgramId',
        );
    });

    it('Rejects withdraw without admin signature or from wrong authority', async () => {
        const impostor = await fundedSigner();
        const dest = await createTokenAccount(await randomAddress());
        const before = readVault();

        assertFailedWith(await send(feePayer, withdrawIx(impostor, dest, 1n)), 'IncorrectAuthority');
        assertFailedWith(
            await send(feePayer, withoutAdminSignature(withdrawIx(admin, dest, 1n))),
            'MissingRequiredSignature',
        );
        assert.deepEqual(readVault(), before);
    });

    it('An admin can run several vaults with independent limits and mints', async () => {
        const otherMint = await createMint();
        const secondLimits: BucketLimits = [
            [BucketKind.Amount, 50n * TOKEN_UNIT, BURST_WINDOW],
            [BucketKind.Amount, 150n * TOKEN_UNIT, DAILY_WINDOW],
        ];
        const { vaultAddress: secondVault, ata: secondAta } = await initializeFundedVault(
            1n,
            VAULT_FUNDING,
            secondLimits,
            otherMint,
        );
        const dest1 = await createTokenAccount(await randomAddress(), mint);
        const dest2 = await createTokenAccount(await randomAddress(), otherMint);

        assertSucceeded(await send(feePayer, withdrawIx(admin, dest1, BURST_CAP, vault, vaultAta)));
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, dest1, 1n, vault, vaultAta)),
            RateLimitError.RateLimited,
        );

        assertSucceeded(await send(feePayer, withdrawIx(admin, dest2, 50n * TOKEN_UNIT, secondVault, secondAta)));
        assertRateLimitError(
            await send(feePayer, withdrawIx(admin, dest2, 1n, secondVault, secondAta)),
            RateLimitError.RateLimited,
        );
    });

    it('Rejects uninitialized program-owned accounts and accounts owned by another program', async () => {
        const attacker = await fundedSigner();
        const fakeVault = await generateKeyPairSigner();
        const dest = await createTokenAccount(await randomAddress());

        assertSucceeded(
            await send(
                attacker,
                getCreateAccountInstruction({
                    payer: attacker,
                    newAccount: fakeVault,
                    lamports: svm.minimumBalanceForRentExemption(VAULT_ACCOUNT_SIZE),
                    space: VAULT_ACCOUNT_SIZE,
                    programAddress: programId,
                }),
            ),
        );

        assertFailedWith(
            await send(feePayer, withdrawIx(admin, dest, 1n, fakeVault.address, vaultAta)),
            'InvalidAccountData',
        );

        const systemOwned = await randomAddress();
        assertFailedWith(
            await send(feePayer, withdrawIx(admin, dest, 1n, systemOwned, vaultAta)),
            'InvalidAccountOwner',
        );
    });

    it('Rejects wrong discriminator, wrong version, and wrong account size', async () => {
        const dest = await createTokenAccount(await randomAddress());
        const original = svm.getAccount(vault);
        assert(original.exists);

        for (const offset of [0, 1, 83, 116]) {
            overwriteByte(vault, offset, 9);
            assertFailedWith(await send(feePayer, withdrawIx(admin, dest, 1n)), 'InvalidAccountData');
            svm.setAccount(original);
        }

        for (const [data, space] of [
            [Uint8Array.of(...original.data, 0), VAULT_ACCOUNT_SIZE + 1n],
            [original.data.subarray(0, original.data.length - 1), VAULT_ACCOUNT_SIZE - 1n],
        ] as const) {
            svm.setAccount({ ...original, data, space });
            assertFailedWith(await send(feePayer, withdrawIx(admin, dest, 1n)), 'InvalidAccountData');
        }
        svm.setAccount(original);
    });

    it('Rejects instruction data of the wrong length or unknown discriminator', async () => {
        const { otherAdmin, otherVault, otherAta } = await uninitializedVault();
        const dest = await createTokenAccount(await randomAddress());

        const init = initializeIx(otherAdmin, otherVault, otherAta);
        const wd = withdrawIx(admin, dest, 1n);

        for (const instruction of [
            { ...init, data: Uint8Array.of() },
            { ...init, data: Uint8Array.of(2) },
            { ...init, data: Uint8Array.of(99) },
            { ...init, data: init.data.subarray(0, init.data.length - 1) },
            { ...init, data: Uint8Array.of(...init.data, 0) },
            { ...wd, data: wd.data.subarray(0, wd.data.length - 1) },
            { ...wd, data: Uint8Array.of(...wd.data, 0) },
        ]) {
            assertFailedWith(await send(feePayer, instruction), 'InvalidInstructionData');
        }
        assert.isFalse(svm.getAccount(otherVault).exists);
        assert.equal(tokenBalanceOf(dest), 0n);
    });

    it('Rejects missing and trailing accounts on every instruction', async () => {
        const { otherAdmin, otherVault, otherAta } = await uninitializedVault();
        const dest = await createTokenAccount(await randomAddress());
        const extra = { address: await randomAddress(), role: AccountRole.READONLY };

        const init = initializeIx(otherAdmin, otherVault, otherAta);
        const wd = withdrawIx(admin, dest, 1n);

        for (const instruction of [init, wd]) {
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
        assert.equal(tokenBalanceOf(dest), 0n);
    });
});
