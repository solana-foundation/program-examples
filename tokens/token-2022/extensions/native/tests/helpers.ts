import {
    AccountRole,
    type Address,
    appendTransactionMessageInstruction,
    createTransactionMessage,
    generateKeyPairSigner,
    type KeyPairSigner,
    lamports,
    pipe,
    setTransactionMessageFeePayerSigner,
    signTransactionMessageWithSigners,
    unwrapOption,
} from '@solana/kit';
import { SYSVAR_RENT_ADDRESS } from '@solana/sysvars';
import { SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { getMintDecoder, TOKEN_2022_PROGRAM_ADDRESS } from '@solana-program/token-2022';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM } from 'litesvm';

// Matches the first byte in program/src/lib.rs.
export const Selector = {
    DefaultAccountState: 0,
    MintCloseAuthority: 2,
    MultipleExtensions: 3,
    NonTransferable: 4,
    TransferFee: 6,
} as const;

function writableSigner(signer: KeyPairSigner) {
    return { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer };
}

const programs = [
    { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
    { address: TOKEN_2022_PROGRAM_ADDRESS, role: AccountRole.READONLY },
] as const;

export async function sendMint(data: number[], extraAuthority?: Address) {
    const svm = new LiteSVM();
    const programAddress = (await generateKeyPairSigner()).address;
    svm.addProgramFromFile(programAddress, 'tests/fixtures/token_2022_extensions_native_program.so');
    const payer = await generateKeyPairSigner();
    svm.airdrop(payer.address, lamports(1_000_000_000n));

    const authority = await generateKeyPairSigner();
    const mint = await generateKeyPairSigner();
    const ix = {
        programAddress,
        accounts: [
            writableSigner(mint),
            data[0] === Selector.DefaultAccountState
                ? { address: authority.address, role: AccountRole.READONLY_SIGNER as const, signer: authority }
                : { address: authority.address, role: AccountRole.READONLY },
            ...(extraAuthority ? [{ address: extraAuthority, role: AccountRole.READONLY as const }] : []),
            writableSigner(payer),
            { address: SYSVAR_RENT_ADDRESS, role: AccountRole.READONLY },
            ...programs,
        ],
        data: new Uint8Array(data),
    };
    const message = pipe(
        createTransactionMessage({ version: 0 }),
        m => setTransactionMessageFeePayerSigner(payer, m),
        m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
        m => appendTransactionMessageInstruction(ix, m),
    );
    const result = svm.sendTransaction(await signTransactionMessageWithSigners(message));
    return { result, svm, mint, payer, authority };
}

export async function createExtendedMint(
    selector: number,
    decimals: number,
    expectedSize: number,
    extraAuthority?: Address,
) {
    const { result, svm, mint, payer, authority } = await sendMint([selector, decimals], extraAuthority);
    if (result instanceof FailedTransactionMetadata) throw new Error(result.toString());
    const account = svm.getAccount(mint.address);
    if (!account?.exists) throw new Error('Mint account not found');
    assert.equal(account.programAddress, TOKEN_2022_PROGRAM_ADDRESS);
    assert.equal(account.data.length, expectedSize);
    const state = getMintDecoder().decode(account.data);
    assert.equal(state.decimals, decimals);
    assert.equal(unwrapOption(state.mintAuthority), authority.address);
    assert.equal(unwrapOption(state.freezeAuthority), authority.address);
    return { payer, extensions: unwrapOption(state.extensions) ?? [] };
}
