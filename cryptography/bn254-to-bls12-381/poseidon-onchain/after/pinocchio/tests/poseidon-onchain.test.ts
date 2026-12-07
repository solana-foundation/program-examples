import { readFileSync } from 'node:fs';
import {
    type AccountMeta,
    type AccountSignerMeta,
    address,
    type Address,
    AccountRole,
    appendTransactionMessageInstruction,
    createTransactionMessage,
    generateKeyPairSigner,
    getAddressEncoder,
    getBase16Codec,
    type KeyPairSigner,
    lamports,
    pipe,
    setTransactionMessageFeePayerSigner,
    signTransactionMessageWithSigners,
} from '@solana/kit';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM, TransactionMetadata } from 'litesvm';

const PROGRAM = 'tests/fixtures/poseidon_onchain_bls12_381_pinocchio_program.so';
const VECTORS = 'tests/vectors/bls12_381.json';

const IX_COMMIT = 0;
const IX_REVEAL = 1;

const ERR_INVALID_COMMITMENT_ACCOUNT = 'InstructionErrorCustom { code: 1 }';
const ERR_ALREADY_COMMITTED = 'InstructionErrorCustom { code: 2 }';
const ERR_INPUT_NOT_CANONICAL = 'InstructionErrorCustom { code: 3 }';
const ERR_COMMITMENT_MISMATCH = 'InstructionErrorCustom { code: 4 }';
const ERR_WRONG_COMMITTER = 'InstructionErrorCustom { code: 5 }';
const ERR_MISSING_REQUIRED_SIGNATURE = 'MissingRequiredSignature';

const SCALAR_FIELD_MODULUS = '73eda753299d7d483339d80809a1d80553bda402fffe5bfeffffffff00000001';

const COMPUTE_BUDGET_PROGRAM = address('ComputeBudget111111111111111111111111111111');
const SET_COMPUTE_UNIT_LIMIT_1_4M = new Uint8Array([2, 0xc0, 0x5c, 0x15, 0x00]);

const hex = (s: string) => Uint8Array.from(getBase16Codec().encode(s));
const plusModulus = (scalar: Uint8Array) =>
    hex(
        (BigInt('0x' + getBase16Codec().decode(scalar)) + BigInt('0x' + SCALAR_FIELD_MODULUS))
            .toString(16)
            .padStart(64, '0'),
    );

describe('poseidon-onchain', () => {
    const svm = new LiteSVM();
    const json = JSON.parse(readFileSync(VECTORS, 'utf8'));
    const v = { value: hex(json.value), salt: hex(json.salt), commitment: hex(json.commitment) };
    let programId: Address;
    let payer: KeyPairSigner;
    let alice: KeyPairSigner;
    let bob: KeyPairSigner;

    before(async () => {
        programId = (await generateKeyPairSigner()).address;
        svm.addProgramFromFile(programId, PROGRAM);

        payer = await generateKeyPairSigner();
        svm.airdrop(payer.address, lamports(1_000_000_000n));
        alice = await generateKeyPairSigner();
        bob = await generateKeyPairSigner();
    });

    async function commitmentAccount(committer?: KeyPairSigner, owner: Address = programId) {
        const account = await generateKeyPairSigner();
        const data = new Uint8Array(64);
        if (committer) {
            data.set(getAddressEncoder().encode(committer.address), 0);
            data.set(v.commitment, 32);
        }
        svm.setAccount({
            address: account.address,
            data,
            executable: false,
            lamports: lamports(1_000_000_000n),
            programAddress: owner,
            space: BigInt(data.length),
        });
        return account;
    }

    function meta(account: KeyPairSigner | Address, role: AccountRole, signerRole: AccountRole) {
        return typeof account === 'string'
            ? ({ address: account, role } as AccountMeta)
            : ({ address: account.address, role: signerRole, signer: account } as AccountSignerMeta);
    }

    async function send(
        commitment: KeyPairSigner | Address,
        committer: KeyPairSigner | Address,
        discriminator: number,
        ...parts: Uint8Array[]
    ) {
        const data = new Uint8Array([discriminator, ...parts.flatMap(part => [...part])]);
        const transactionMessage = pipe(
            createTransactionMessage({ version: 0 }),
            m => setTransactionMessageFeePayerSigner(payer, m),
            m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
            m =>
                appendTransactionMessageInstruction(
                    { programAddress: COMPUTE_BUDGET_PROGRAM, data: SET_COMPUTE_UNIT_LIMIT_1_4M },
                    m,
                ),
            m =>
                appendTransactionMessageInstruction(
                    {
                        programAddress: programId,
                        accounts: [
                            meta(commitment, AccountRole.WRITABLE, AccountRole.WRITABLE_SIGNER),
                            meta(committer, AccountRole.READONLY, AccountRole.READONLY_SIGNER),
                        ],
                        data,
                    },
                    m,
                ),
        );
        const result = svm.sendTransaction(await signTransactionMessageWithSigners(transactionMessage));
        svm.expireBlockhash();
        return result;
    }

    function assertFails(result: TransactionMetadata | FailedTransactionMetadata, error: string) {
        assert(result instanceof FailedTransactionMetadata, 'expected the transaction to fail');
        assert.include(String(result.err()), error);
    }

    it('commits, then reveals the value and salt', async () => {
        const account = await commitmentAccount();
        const commit = await send(account, alice, IX_COMMIT, v.commitment);
        assert(commit instanceof TransactionMetadata, `commit failed: ${commit.toString()}`);

        const reveal = await send(account, alice, IX_REVEAL, v.value, v.salt);
        assert(reveal instanceof TransactionMetadata, `reveal failed: ${reveal.toString()}`);
        console.log(`      reveal: ${reveal.computeUnitsConsumed()} CU`);
    });

    // A commitment cannot be overwritten once set.
    it('rejects a second commit from another committer', async () => {
        const account = await commitmentAccount();
        const commit = await send(account, alice, IX_COMMIT, v.commitment);
        assert(commit instanceof TransactionMetadata, `commit failed: ${commit.toString()}`);

        assertFails(await send(account, bob, IX_COMMIT, v.commitment), ERR_ALREADY_COMMITTED);
    });

    // Front-running: nobody can commit first into someone else's empty account.
    it('rejects a commit into an account whose key the committer does not hold', async () => {
        const account = await commitmentAccount();
        assertFails(await send(account.address, bob, IX_COMMIT, v.commitment), ERR_MISSING_REQUIRED_SIGNATURE);
    });

    // Only the committer can open the commitment.
    it('rejects a reveal by another account', async () => {
        const account = await commitmentAccount(alice);
        assertFails(await send(account, bob, IX_REVEAL, v.value, v.salt), ERR_WRONG_COMMITTER);
    });

    // A reveal needs the committer's signature.
    it('rejects a reveal the committer has not signed', async () => {
        const account = await commitmentAccount(alice);
        assertFails(await send(account, alice.address, IX_REVEAL, v.value, v.salt), ERR_MISSING_REQUIRED_SIGNATURE);
    });

    // Binding: a commitment opens to exactly one value and salt.
    it('rejects a wrong salt', async () => {
        const account = await commitmentAccount(alice);
        const salt = v.salt.slice();
        salt[31] ^= 1;
        assertFails(await send(account, alice, IX_REVEAL, v.value, salt), ERR_COMMITMENT_MISMATCH);
    });

    // Binding: a commitment opens to exactly one value and salt.
    it('rejects a wrong value', async () => {
        const account = await commitmentAccount(alice);
        const value = v.value.slice();
        value[31] ^= 1;
        assertFails(await send(account, alice, IX_REVEAL, value, v.salt), ERR_COMMITMENT_MISMATCH);
    });

    // Values at or above r would give a second opening of the same commitment.
    it('rejects a value equal to the scalar field order', async () => {
        const account = await commitmentAccount(alice);
        assertFails(await send(account, alice, IX_REVEAL, hex(SCALAR_FIELD_MODULUS), v.salt), ERR_INPUT_NOT_CANONICAL);
    });

    // Values at or above r would give a second opening of the same commitment.
    it('rejects a salt equal to the scalar field order', async () => {
        const account = await commitmentAccount(alice);
        assertFails(await send(account, alice, IX_REVEAL, v.value, hex(SCALAR_FIELD_MODULUS)), ERR_INPUT_NOT_CANONICAL);
    });

    // Second opening: x and x + r hash the same unless the program rejects x + r.
    it('rejects the value and salt plus the scalar field order, which hash to the same commitment', async () => {
        const account = await commitmentAccount(alice);
        assertFails(await send(account, alice, IX_REVEAL, plusModulus(v.value), v.salt), ERR_INPUT_NOT_CANONICAL);
        assertFails(await send(account, alice, IX_REVEAL, v.value, plusModulus(v.salt)), ERR_INPUT_NOT_CANONICAL);
    });

    // Out-of-range bytes must not be reduced silently.
    it('rejects the largest 32-byte input', async () => {
        const account = await commitmentAccount(alice);
        assertFails(
            await send(account, alice, IX_REVEAL, new Uint8Array(32).fill(0xff), v.salt),
            ERR_INPUT_NOT_CANONICAL,
        );
    });

    // Only accounts this program owns hold its commitments.
    it('rejects a commitment account the program does not own', async () => {
        const account = await commitmentAccount(alice, payer.address);
        assertFails(await send(account, alice, IX_REVEAL, v.value, v.salt), ERR_INVALID_COMMITMENT_ACCOUNT);
    });
});
