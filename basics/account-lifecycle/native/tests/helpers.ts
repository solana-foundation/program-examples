import {
    AccountRole,
    appendTransactionMessageInstruction,
    createTransactionMessage,
    addCodecSizePrefix,
    generateKeyPairSigner,
    getAddressEncoder,
    getProgramDerivedAddress,
    getStructCodec,
    getU8Codec,
    getU32Codec,
    getUtf8Codec,
    lamports,
    pipe,
    setTransactionMessageFeePayerSigner,
    signTransactionMessageWithSigners,
} from '@solana/kit';
import { SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM } from 'litesvm';

// Borsh encodes each UTF-8 string with a little-endian u32 byte count.
const text = addCodecSizePrefix(getUtf8Codec(), getU32Codec());
export const address = getStructCodec([
    ['name', text],
    ['houseNumber', getU8Codec()],
    ['street', text],
    ['city', text],
]);
export const region = getStructCodec([
    ['state', text],
    ['zip', getU32Codec()],
]);
export const work = getStructCodec([
    ['name', text],
    ['position', text],
    ['company', text],
    ['yearsEmployed', getU8Codec()],
]);

export const initial = { name: 'Joë', houseNumber: 136, street: 'Mile High Dr.', city: 'Solana Beach' };
export const location = { state: 'CA', zip: 92075 };
export const job = { name: 'Joë', position: 'Engineer', company: 'Anza', yearsEmployed: 2 };

export const instruction = { create: 0, reallocAddress: 1, reallocWork: 2, close: 3 } as const;
export const layout = { address: 0, extended: 1, work: 2 } as const;

export async function setup() {
    const svm = new LiteSVM();
    const programAddress = (await generateKeyPairSigner()).address;
    svm.addProgramFromFile(programAddress, 'tests/fixtures/account_lifecycle_native_program.so');
    // A separate fee payer lets the tests measure exact rent changes for the user.
    const sponsor = await generateKeyPairSigner();
    const user = await generateKeyPairSigner();
    for (const signer of [sponsor, user]) svm.airdrop(signer.address, lamports(1_000_000_000n));
    const [profile] = await getProgramDerivedAddress({
        programAddress,
        seeds: ['profile', getAddressEncoder().encode(user.address)],
    });

    async function send(tag: number, payload: ArrayLike<number> = [], signer = user, signed = true) {
        const ix = {
            programAddress,
            accounts: [
                { address: profile, role: AccountRole.WRITABLE },
                signed
                    ? { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer }
                    : { address: signer.address, role: AccountRole.WRITABLE as const },
                { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
            ],
            data: new Uint8Array([tag, ...Array.from(payload)]),
        };
        const message = pipe(
            createTransactionMessage({ version: 0 }),
            m => setTransactionMessageFeePayerSigner(sponsor, m),
            m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
            m => appendTransactionMessageInstruction(ix, m),
        );
        const result = svm.sendTransaction(await signTransactionMessageWithSigners(message));
        svm.expireBlockhash();
        return result;
    }

    async function apply(tag: number, payload?: ArrayLike<number>) {
        const result = await send(tag, payload);
        if (result instanceof FailedTransactionMetadata) throw new Error(result.toString());
    }

    function read() {
        const account = svm.getAccount(profile);
        assert(account.exists, 'expected a profile');
        assert.equal(account.programAddress, programAddress);
        return account;
    }

    return { svm, user, profile, send, apply, read };
}
