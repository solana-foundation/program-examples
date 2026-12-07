import { readFileSync } from 'node:fs';
import {
    type AccountMeta,
    type AccountSignerMeta,
    type Address,
    AccountRole,
    appendTransactionMessageInstruction,
    createKeyPairSignerFromPrivateKeyBytes,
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

const PROGRAM = 'tests/fixtures/poseidon_bls12_381_pinocchio_program.so';
const VECTORS = 'tests/vectors/bls12_381.json';

const IX_VERIFY = 0;

const ERR_INVALID_INPUT_LENGTH = 'InstructionErrorCustom { code: 0 }';
const ERR_PROOF_VERIFICATION_FAILED = 'InstructionErrorCustom { code: 3 }';
const ERR_PUBLIC_INPUT_NOT_CANONICAL = 'InstructionErrorCustom { code: 4 }';
const ERR_MISSING_REQUIRED_SIGNATURE = 'MissingRequiredSignature';

const G1_POINT = 96;
const SCALAR_FIELD_MODULUS = '73eda753299d7d483339d80809a1d80553bda402fffe5bfeffffffff00000001';

const hex = (s: string) => Uint8Array.from(getBase16Codec().encode(s));

interface Vectors {
    proof: Uint8Array;
    proofSwappedHalves: Uint8Array;
    publicInputs: Uint8Array;
    signer: Uint8Array;
    derivedInputs: Uint8Array;
}

function vectors(): Vectors {
    const json = JSON.parse(readFileSync(VECTORS, 'utf8'));
    return {
        proof: hex(json.proof),
        proofSwappedHalves: hex(json.proofSwappedHalves),
        publicInputs: hex(json.publicInputs),
        signer: hex(json.signer),
        derivedInputs: hex(json.derivedInputs),
    };
}

describe('poseidon', () => {
    const svm = new LiteSVM();
    const v = vectors();
    let programId: Address;
    let payer: KeyPairSigner;
    let bound: KeyPairSigner;
    let other: KeyPairSigner;

    before(async () => {
        programId = (await generateKeyPairSigner()).address;
        svm.addProgramFromFile(programId, PROGRAM);

        payer = await generateKeyPairSigner();
        svm.airdrop(payer.address, lamports(1_000_000_000n));
        bound = await createKeyPairSignerFromPrivateKeyBytes(new Uint8Array(32).fill(1));
        other = await generateKeyPairSigner();
    });

    async function send(signer: KeyPairSigner | Address, ...parts: Uint8Array[]) {
        const data = new Uint8Array([IX_VERIFY, ...parts.flatMap(part => [...part])]);
        const signerMeta: AccountMeta | AccountSignerMeta =
            typeof signer === 'string'
                ? { address: signer, role: AccountRole.READONLY }
                : { address: signer.address, role: AccountRole.READONLY_SIGNER, signer };
        const transactionMessage = pipe(
            createTransactionMessage({ version: 0 }),
            m => setTransactionMessageFeePayerSigner(payer, m),
            m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
            m =>
                appendTransactionMessageInstruction(
                    {
                        programAddress: programId,
                        accounts: [signerMeta],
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

    it('derives the signer the vectors were made for', () => {
        assert.deepEqual(new Uint8Array(getAddressEncoder().encode(bound.address)), v.signer);
    });

    it('verifies a proof bound to the signer', async () => {
        const result = await send(bound, v.proof, v.publicInputs);

        assert(result instanceof TransactionMetadata, `transaction failed: ${result.toString()}`);
        console.log(`      verify, 2 public inputs plus the signer: ${result.computeUnitsConsumed()} CU`);
    });

    // Binding: a proof made for one address cannot be used by another.
    it('rejects the proof when a different account signs', async () => {
        const result = await send(other, v.proof, v.publicInputs);

        assertFails(result, ERR_PROOF_VERIFICATION_FAILED);
    });

    // Binding: only the holder of the bound address can submit the proof.
    it('rejects the bound address when it has not signed', async () => {
        const result = await send(bound.address, v.proof, v.publicInputs);

        assertFails(result, ERR_MISSING_REQUIRED_SIGNATURE);
    });

    // Binding: the caller cannot supply the signer-derived inputs themselves.
    it('rejects signer-derived public inputs passed in the instruction data', async () => {
        const result = await send(other, v.proof, v.publicInputs, v.derivedInputs);

        assertFails(result, ERR_INVALID_INPUT_LENGTH);
    });

    // The halves are bound in order, so a different address cannot match by swapping them.
    it('rejects a proof made with the address halves swapped', async () => {
        const result = await send(bound, v.proofSwappedHalves, v.publicInputs);

        assertFails(result, ERR_PROOF_VERIFICATION_FAILED);
    });

    // A proof only holds for the public inputs it was made with.
    it('rejects a proof for a different public input', async () => {
        const wrong = v.publicInputs.slice();
        wrong[31] ^= 1;
        const result = await send(bound, v.proof, wrong);

        assertFails(result, ERR_PROOF_VERIFICATION_FAILED);
    });

    // Values at or above r would let one proof verify for two different inputs.
    const rangeCases: [string, number, string][] = [
        ['rejects a public input equal to the scalar field order', 0, ERR_PUBLIC_INPUT_NOT_CANONICAL],
        ['accepts the largest scalar as a public input and fails the proof check', 1, ERR_PROOF_VERIFICATION_FAILED],
    ];
    for (const [name, belowOrder, error] of rangeCases) {
        it(name, async () => {
            const inputs = v.publicInputs.slice();
            inputs.set(hex(SCALAR_FIELD_MODULUS), 0);
            inputs[31] -= belowOrder;
            const result = await send(bound, v.proof, inputs);

            assertFails(result, error);
        });
    }

    // Changing any proof point breaks the pairing equation.
    it('rejects a tampered proof', async () => {
        const tampered = v.proof.slice();
        tampered.copyWithin(tampered.length - G1_POINT, 0, G1_POINT);
        const result = await send(bound, tampered, v.publicInputs);

        assertFails(result, ERR_PROOF_VERIFICATION_FAILED);
    });

    // Input count must match the key, or inputs would be dropped or invented.
    it('rejects fewer public inputs than the verifying key expects', async () => {
        const result = await send(bound, v.proof, v.publicInputs.subarray(32));

        assertFails(result, ERR_INVALID_INPUT_LENGTH);
    });

    // Extra inputs must not be silently ignored.
    it('rejects more public inputs than the verifying key expects', async () => {
        const result = await send(bound, v.proof, v.publicInputs, new Uint8Array(32));

        assertFails(result, ERR_INVALID_INPUT_LENGTH);
    });

    // Short input must not be read as a shorter proof.
    it('rejects a truncated proof', async () => {
        const result = await send(bound, v.proof.subarray(1), v.publicInputs);

        assertFails(result, ERR_INVALID_INPUT_LENGTH);
    });
});
