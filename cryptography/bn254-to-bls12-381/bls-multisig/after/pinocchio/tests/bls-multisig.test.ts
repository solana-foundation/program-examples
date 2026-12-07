import { bls12_381 } from '@noble/curves/bls12-381.js';
import { createHash } from 'node:crypto';
import {
    type Address,
    appendTransactionMessageInstruction,
    createTransactionMessage,
    generateKeyPairSigner,
    getBase16Codec,
    type KeyPairSigner,
    lamports,
    pipe,
    setTransactionMessageFeePayerSigner,
    signTransactionMessageWithSigners,
} from '@solana/kit';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM, TransactionMetadata } from 'litesvm';

const PROGRAM = 'tests/fixtures/bls_multisig_bls12_381_pinocchio_program.so';

const ERR_INVALID_INPUT_LENGTH = 'InstructionErrorCustom { code: 0 }';
const ERR_SYSCALL_FAILED = 'InstructionErrorCustom { code: 1 }';
const ERR_AGGREGATE_VERIFY_FAILED = 'InstructionErrorCustom { code: 3 }';
const ERR_IDENTITY_POINT = 'InstructionErrorCustom { code: 4 }';

const hex = (s: string) => Uint8Array.from(getBase16Codec().encode(s));

interface Vectors {
    pubkeys: Uint8Array[];
    negatedFirstPubkey: Uint8Array;
    negatedMessageHash: Uint8Array;
    negatedOtherMessageHash: Uint8Array;
    aggregateSignature: Uint8Array;
    identityG1: Uint8Array;
}

const DST = 'BLS_SIG_BLS12381G1_XMD:SHA-256_SSWU_RO_POP_';

/** A point on the G2 curve with `x = 1 + i`, outside the prime-order subgroup, encoded like `toBytes(false)`. */
const OFF_SUBGROUP_G2 = hex(
    '0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000011934ffa59d993a4bcbe529440126a8af9f7bff4bc127e15ab9f75688bf07e7157d06cb8933608b225495cba14be0d33d02066bca274eb64b2410222895b74acec54cf001baf6c7aeeff616820743dce87eddb1700e7a2d717dc4cea5582195e1',
);

// Fixed seeds keep the vectors the same on every run. Never derive real keys like this.
function vectors(): Vectors {
    const bls = bls12_381.shortSignatures;
    const keys = [1, 2, 3].map(signer =>
        bls.keygen(Uint8Array.from(createHash('sha512').update(`signer ${signer}`).digest().subarray(0, 48))),
    );
    const hashed = bls.hash(new TextEncoder().encode('approve proposal #42'), DST);
    const otherHashed = bls.hash(new TextEncoder().encode('approve proposal #43'), DST);

    return {
        pubkeys: keys.map(k => k.publicKey.toBytes(false)),
        negatedFirstPubkey: keys[0].publicKey.negate().toBytes(false),
        negatedMessageHash: hashed.negate().toBytes(false),
        negatedOtherMessageHash: otherHashed.negate().toBytes(false),
        aggregateSignature: bls.aggregateSignatures(keys.map(k => bls.sign(hashed, k.secretKey))).toBytes(false),
        identityG1: bls12_381.G1.Point.ZERO.toBytes(false),
    };
}

describe('bls multisig', () => {
    const svm = new LiteSVM();
    const v = vectors();
    let programId: Address;
    let payer: KeyPairSigner;

    before(async () => {
        programId = (await generateKeyPairSigner()).address;
        svm.addProgramFromFile(programId, PROGRAM);

        payer = await generateKeyPairSigner();
        svm.airdrop(payer.address, lamports(1_000_000_000n));
    });

    async function verify(signature: Uint8Array, negatedMessageHash: Uint8Array, pubkeys: Uint8Array[]) {
        const data = new Uint8Array([...signature, ...negatedMessageHash, ...pubkeys.flatMap(key => [...key])]);
        const transactionMessage = pipe(
            createTransactionMessage({ version: 0 }),
            m => setTransactionMessageFeePayerSigner(payer, m),
            m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
            m => appendTransactionMessageInstruction({ programAddress: programId, data }, m),
        );
        const result = svm.sendTransaction(await signTransactionMessageWithSigners(transactionMessage));
        svm.expireBlockhash();
        return result;
    }

    function assertFails(result: TransactionMetadata | FailedTransactionMetadata, error: string) {
        assert(result instanceof FailedTransactionMetadata, 'expected the transaction to fail');
        assert.include(String(result.err()), error);
    }

    it('verifies an aggregate signature from all signers', async () => {
        const result = await verify(v.aggregateSignature, v.negatedMessageHash, v.pubkeys);

        assert(result instanceof TransactionMetadata, `transaction failed: ${result.toString()}`);
        console.log(`      verify, ${v.pubkeys.length} signers: ${result.computeUnitsConsumed()} CU`);
    });

    // Replay: a signature over one message must not approve another.
    it('rejects the signature for a different message', async () => {
        const result = await verify(v.aggregateSignature, v.negatedOtherMessageHash, v.pubkeys);

        assertFails(result, ERR_AGGREGATE_VERIFY_FAILED);
    });

    // A signature from all signers must not pass for a smaller key set.
    it('rejects the signature when one signer key is missing', async () => {
        const result = await verify(v.aggregateSignature, v.negatedMessageHash, v.pubkeys.slice(0, 2));

        assertFails(result, ERR_AGGREGATE_VERIFY_FAILED);
    });

    // Forgery: e(O, Q) == 1, so an identity signature would pass for any message.
    it('rejects an identity signature', async () => {
        const result = await verify(v.identityG1, v.negatedMessageHash, v.pubkeys);

        assertFails(result, ERR_IDENTITY_POINT);
    });

    // Forgery: an identity hash makes the pairing product 1 without a signature.
    it('rejects an identity message hash', async () => {
        const result = await verify(v.aggregateSignature, v.identityG1, v.pubkeys);

        assertFails(result, ERR_IDENTITY_POINT);
    });

    // Forgery: keys that cancel out give an identity aggregate that any signature can match.
    it('rejects keys that sum to the identity', async () => {
        const result = await verify(v.aggregateSignature, v.negatedMessageHash, [v.pubkeys[0], v.negatedFirstPubkey]);

        assertFails(result, ERR_IDENTITY_POINT);
    });

    // Malformed keys are rejected by the syscall, not silently accepted.
    it('rejects a key that is not on the curve', async () => {
        const malformed = v.pubkeys[1].slice();
        malformed[malformed.length - 1] ^= 1;
        const result = await verify(v.aggregateSignature, v.negatedMessageHash, [
            v.pubkeys[0],
            malformed,
            v.pubkeys[2],
        ]);

        assertFails(result, ERR_SYSCALL_FAILED);
    });

    // Small-subgroup keys could cancel out other keys; the pairing rejects them.
    it('rejects a key outside the prime-order subgroup', async () => {
        const result = await verify(v.aggregateSignature, v.negatedMessageHash, [v.pubkeys[0], OFF_SUBGROUP_G2]);

        assertFails(result, ERR_SYSCALL_FAILED);
    });

    // Trailing or missing bytes must not shift how points are read.
    it('rejects input that is not whole points', async () => {
        const truncated = v.pubkeys[2].subarray(1);
        assertFails(
            await verify(v.aggregateSignature, v.negatedMessageHash, [v.pubkeys[0], v.pubkeys[1], truncated]),
            ERR_INVALID_INPUT_LENGTH,
        );
        assertFails(await verify(v.aggregateSignature, v.negatedMessageHash, []), ERR_INVALID_INPUT_LENGTH);
    });
});
