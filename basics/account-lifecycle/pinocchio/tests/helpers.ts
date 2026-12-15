import {
    AccountRole,
    appendTransactionMessageInstruction,
    createTransactionMessage,
    fixCodecSize,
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

const text16 = fixCodecSize(getUtf8Codec(), 16);
const text8 = fixCodecSize(getUtf8Codec(), 8);
export const address = getStructCodec([
    ['name', text16],
    ['houseNumber', getU8Codec()],
    ['street', text16],
    ['city', text16],
]);
export const region = getStructCodec([
    ['state', text8],
    ['zip', getU32Codec()],
]);
export const work = getStructCodec([
    ['name', text8],
    ['position', text8],
    ['company', text8],
    ['yearsEmployed', getU8Codec()],
]);

export const initial = { name: 'Joe C', houseNumber: 136, street: 'Mile High Dr.', city: 'Solana Beach' };
export const location = { state: 'CA', zip: 92075 };
export const job = { name: 'Joe C', position: 'Engineer', company: 'Anza', yearsEmployed: 2 };

export async function setup() {
    const svm = new LiteSVM();
    const programAddress = (await generateKeyPairSigner()).address;
    svm.addProgramFromFile(programAddress, 'tests/fixtures/account_lifecycle_pinocchio_program.so');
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
        return svm.sendTransaction(await signTransactionMessageWithSigners(message));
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
