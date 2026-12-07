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
const ERR_INVALID_VERIFYING_KEY_ACCOUNT = 'InstructionErrorCustom { code: 5 }';
const ERR_IDENTITY_IN_VERIFYING_KEY = 'InstructionErrorCustom { code: 6 }';
const ERR_MISSING_REQUIRED_SIGNATURE = 'MissingRequiredSignature';

const G1_POINT = 96;
const G2_POINT = 192;
const IDENTITY_FIRST_BYTE = 0x40;
const SCALAR_FIELD_MODULUS = '73eda753299d7d483339d80809a1d80553bda402fffe5bfeffffffff00000001';

const hex = (s: string) => Uint8Array.from(getBase16Codec().encode(s));

function identity(size: number): Uint8Array {
    const point = new Uint8Array(size);
    point[0] = IDENTITY_FIRST_BYTE;
    return point;
}

interface Vectors {
    verifyingKey: Uint8Array;
    proof: Uint8Array;
    proofSwappedHalves: Uint8Array;
    publicInputs: Uint8Array;
    signer: Uint8Array;
    derivedInputs: Uint8Array;
}

function vectors(): Vectors {
    const json = JSON.parse(readFileSync(VECTORS, 'utf8'));
    return {
        verifyingKey: hex(json.verifyingKey),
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

    async function verifyingKeyAccount(data: Uint8Array, owner: Address = programId) {
        const address = (await generateKeyPairSigner()).address;
        svm.setAccount({
            address,
            data,
            executable: false,
            lamports: lamports(1_000_000_000n),
            programAddress: owner,
            space: BigInt(data.length),
        });
        return address;
    }

    async function send(verifyingKey: Address, signer: KeyPairSigner | Address, ...parts: Uint8Array[]) {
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
                        accounts: [{ address: verifyingKey, role: AccountRole.READONLY }, signerMeta],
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
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const result = await send(vk, bound, v.proof, v.publicInputs);

        assert(result instanceof TransactionMetadata, `transaction failed: ${result.toString()}`);
        console.log(`      verify, 2 public inputs plus the signer: ${result.computeUnitsConsumed()} CU`);
    });

    it('rejects the proof when a different account signs', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const result = await send(vk, other, v.proof, v.publicInputs);

        assertFails(result, ERR_PROOF_VERIFICATION_FAILED);
    });

    it('rejects the bound address when it has not signed', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const result = await send(vk, bound.address, v.proof, v.publicInputs);

        assertFails(result, ERR_MISSING_REQUIRED_SIGNATURE);
    });

    it('rejects signer-derived public inputs passed in the instruction data', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const result = await send(vk, other, v.proof, v.publicInputs, v.derivedInputs);

        assertFails(result, ERR_INVALID_INPUT_LENGTH);
    });

    it('rejects a proof made with the address halves swapped', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const result = await send(vk, bound, v.proofSwappedHalves, v.publicInputs);

        assertFails(result, ERR_PROOF_VERIFICATION_FAILED);
    });

    it('rejects a proof for a different public input', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const wrong = v.publicInputs.slice();
        wrong[31] ^= 1;
        const result = await send(vk, bound, v.proof, wrong);

        assertFails(result, ERR_PROOF_VERIFICATION_FAILED);
    });

    const rangeCases: [string, number, string][] = [
        ['rejects a public input equal to the scalar field order', 0, ERR_PUBLIC_INPUT_NOT_CANONICAL],
        ['accepts the largest scalar as a public input and fails the proof check', 1, ERR_PROOF_VERIFICATION_FAILED],
    ];
    for (const [name, belowOrder, error] of rangeCases) {
        it(name, async () => {
            const vk = await verifyingKeyAccount(v.verifyingKey);
            const inputs = v.publicInputs.slice();
            inputs.set(hex(SCALAR_FIELD_MODULUS), 0);
            inputs[31] -= belowOrder;
            const result = await send(vk, bound, v.proof, inputs);

            assertFails(result, error);
        });
    }

    it('rejects a tampered proof', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const tampered = v.proof.slice();
        tampered.copyWithin(tampered.length - G1_POINT, 0, G1_POINT);
        const result = await send(vk, bound, tampered, v.publicInputs);

        assertFails(result, ERR_PROOF_VERIFICATION_FAILED);
    });

    it('rejects a verifying key made of zeros', async () => {
        const vk = await verifyingKeyAccount(new Uint8Array(v.verifyingKey.length));
        const result = await send(vk, bound, new Uint8Array(v.proof.length), v.publicInputs);

        assertFails(result, ERR_IDENTITY_IN_VERIFYING_KEY);
    });

    const keyPoints: [string, number, number][] = [
        ['alpha', 0, G1_POINT],
        ['beta', G1_POINT, G2_POINT],
        ['gamma', G1_POINT + G2_POINT, G2_POINT],
        ['delta', G1_POINT + 2 * G2_POINT, G2_POINT],
    ];
    for (const [name, offset, size] of keyPoints) {
        it(`rejects a verifying key whose ${name} is the identity`, async () => {
            const key = v.verifyingKey.slice();
            key.set(identity(size), offset);
            const vk = await verifyingKeyAccount(key);
            const result = await send(vk, bound, v.proof, v.publicInputs);

            assertFails(result, ERR_IDENTITY_IN_VERIFYING_KEY);
        });
    }

    it('rejects fewer public inputs than the verifying key expects', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const result = await send(vk, bound, v.proof, v.publicInputs.subarray(32));

        assertFails(result, ERR_INVALID_INPUT_LENGTH);
    });

    it('rejects more public inputs than the verifying key expects', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const result = await send(vk, bound, v.proof, v.publicInputs, new Uint8Array(32));

        assertFails(result, ERR_INVALID_INPUT_LENGTH);
    });

    it('rejects a truncated proof', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey);
        const result = await send(vk, bound, v.proof.subarray(1), v.publicInputs);

        assertFails(result, ERR_INVALID_INPUT_LENGTH);
    });

    it('rejects a verifying key account the program does not own', async () => {
        const vk = await verifyingKeyAccount(v.verifyingKey, payer.address);
        const result = await send(vk, bound, v.proof, v.publicInputs);

        assertFails(result, ERR_INVALID_VERIFYING_KEY_ACCOUNT);
    });
});
