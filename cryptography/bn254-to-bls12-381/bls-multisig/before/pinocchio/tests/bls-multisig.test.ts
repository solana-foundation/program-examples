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

const PROGRAM = 'tests/fixtures/bls_multisig_bn254_pinocchio_program.so';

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

const BN254_FIELD_MODULUS = 0x30644e72e131a029b85045b68181585d97816a916871ca8d3c208c16d87cfd47n;

/** Negates an EIP-197 G2 point `x.c1 ‖ x.c0 ‖ y.c1 ‖ y.c0` by replacing y with p - y. */
function negateG2(point: Uint8Array): Uint8Array {
    const negated = point.slice();
    for (const offset of [64, 96]) {
        const y = BigInt('0x' + getBase16Codec().decode(point.subarray(offset, offset + 32)));
        negated.set(hex(((BN254_FIELD_MODULUS - y) % BN254_FIELD_MODULUS).toString(16).padStart(64, '0')), offset);
    }
    return negated;
}

// Precomputed for the message "approve proposal #42" with mcl-wasm (BN_SNARK1),
// so the tests need no BN254 signing library. The secrets are 5, 7 and 11, chosen
// so the values are easy to check: the pubkeys are 5G, 7G and 11G, and the full
// aggregate signature is 23 * H(m). Never use secrets like these for real keys.
// The other message hash is the G1 generator, standing in for H(m) of any other message.
function vectors(): Vectors {
    const pubkeys = [
        '0a09ccf561b55fd99d1c1208dee1162457b57ac5af3759d50671e510e428b2a12e539c423b302d13f4e5773c603948eaf5db5df8ae8a9a9113708390a06410d819b763513924a736e4eebd0d78c91c1bc1d657fee4214057d21414011cfcc7632f8d9f9ab83727c77a2fec063cb7b6e5eb23044ccf535ad49d46d394fb6f6bf6',
        '2903ba015a9abde26a5d081e84551e63be0fd4516e46ee6d593edeba46362455224bdc5d4327fcf8ed702e01de1c2f1657a253ba75e32a89c390142aaa28b30803c8b7cda6b2dedb7aeeaf5fda464ad17036bea1c4e6f7adbaed1ebe0335e0d81d92fff52a265017eeccb372e37d7a7bd431800eca28dfd82e21e8054114233f',
        '228b515a17f28b89920873207477f8c7fc05582debaf3184febf1cfdedc5ce8812bb1156a9f6b360fcb2614e15d8a3ff07f2c699dc69ca830b20d2df91fe9cd32b15dc62a5c9e36597914ddbbfde48806a8eabe45c8d3cccf9578ad08e058f9202a4fd764f52470e2fcfff325fb9692f55d6b8b077eefeaa04e07152b4d1fa94',
    ].map(hex);
    return {
        pubkeys,
        negatedFirstPubkey: negateG2(pubkeys[0]),
        negatedMessageHash: hex(
            '093cccf0e7508f50d86197799d553d23be9a52fecf9fa7d309f3f6a6a0bae1dd25592fd60d368265921cb7232eec3492210e46b4b95682469e7590b0d2df6f28',
        ),
        negatedOtherMessageHash: hex('01'.padStart(64, '0') + '02'.padStart(64, '0')),
        aggregateSignature: hex(
            '2c1d1496e8c9075aa8332bb44b6ea7cb4fd5f03bd5f1a993dba8d492e64dcde31c0da01f994fe39a87361abf8fc3d6318e1a8eb8cab93a2be8edcb08824a298a',
        ),
        identityG1: new Uint8Array(64),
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
