import {
    AccountRole,
    type Address,
    appendTransactionMessageInstructions,
    createTransactionMessage,
    generateKeyPairSigner,
    type Instruction,
    type KeyPairSigner,
    lamports,
    pipe,
    setTransactionMessageFeePayerSigner,
    signTransactionMessageWithSigners,
    unwrapOption,
} from '@solana/kit';
import { SYSVAR_RENT_ADDRESS } from '@solana/sysvars';
import { getCreateAccountInstruction, SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { getInitializeMint2Instruction, getMintDecoder, TOKEN_2022_PROGRAM_ADDRESS } from '@solana-program/token-2022';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM } from 'litesvm';

// Matches the first byte in program/src/processor.rs.
export const Selector = {
    DefaultAccountState: 0,
    InterestBearing: 1,
    MintCloseAuthority: 2,
    MultipleExtensions: 3,
    NonTransferable: 4,
    PermanentDelegate: 5,
    TransferFee: 6,
    ImmutableOwner: 7,
    MemoTransfer: 8,
} as const;

export async function setup() {
    const svm = new LiteSVM();
    const programAddress = (await generateKeyPairSigner()).address;
    svm.addProgramFromFile(programAddress, 'tests/fixtures/token_2022_extensions_pinocchio_program.so');
    const payer = await generateKeyPairSigner();
    svm.airdrop(payer.address, lamports(1_000_000_000n));

    async function send(...instructions: Instruction[]) {
        const message = pipe(
            createTransactionMessage({ version: 0 }),
            m => setTransactionMessageFeePayerSigner(payer, m),
            m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
            m => appendTransactionMessageInstructions(instructions, m),
        );
        return svm.sendTransaction(await signTransactionMessageWithSigners(message));
    }

    async function sendExpectSuccess(...instructions: Instruction[]) {
        const result = await send(...instructions);
        if (result instanceof FailedTransactionMetadata) throw new Error(result.toString());
    }

    return { svm, programAddress, payer, send, sendExpectSuccess };
}

function writableSigner(signer: KeyPairSigner) {
    return { address: signer.address, role: AccountRole.WRITABLE_SIGNER as const, signer };
}

const programs = [
    { address: SYSTEM_PROGRAM_ADDRESS, role: AccountRole.READONLY },
    { address: TOKEN_2022_PROGRAM_ADDRESS, role: AccountRole.READONLY },
] as const;

export async function createExtendedMint(
    selector: number,
    decimals: number,
    expectedSize: number,
    extraAuthority?: Address,
) {
    const { svm, programAddress, payer, sendExpectSuccess } = await setup();
    const mint = await generateKeyPairSigner();
    await sendExpectSuccess({
        programAddress,
        accounts: [
            writableSigner(mint),
            { address: payer.address, role: AccountRole.READONLY }, // mint and freeze authority
            ...(extraAuthority ? [{ address: extraAuthority, role: AccountRole.READONLY as const }] : []),
            writableSigner(payer),
            { address: SYSVAR_RENT_ADDRESS, role: AccountRole.READONLY },
            ...programs,
        ],
        data: new Uint8Array([selector, decimals]),
    });

    const account = svm.getAccount(mint.address);
    if (!account?.exists) throw new Error('Mint account not found');
    assert.equal(account.programAddress, TOKEN_2022_PROGRAM_ADDRESS);
    assert.equal(account.data.length, expectedSize);
    const state = getMintDecoder().decode(account.data);
    assert.equal(state.decimals, decimals);
    assert.equal(unwrapOption(state.mintAuthority), payer.address);
    assert.equal(unwrapOption(state.freezeAuthority), payer.address);
    return { payer, extensions: unwrapOption(state.extensions) ?? [] };
}

export async function createExtendedAccount(selector: number, owner?: Address) {
    const ctx = await setup();
    const { svm, programAddress, payer, sendExpectSuccess } = ctx;
    const mint = await generateKeyPairSigner();
    const decimals = 2;
    const space = 82n; // Plain mint. These extensions live on the token account.
    await sendExpectSuccess(
        getCreateAccountInstruction({
            payer,
            newAccount: mint,
            lamports: svm.minimumBalanceForRentExemption(space),
            space,
            programAddress: TOKEN_2022_PROGRAM_ADDRESS,
        }),
        getInitializeMint2Instruction({
            mint: mint.address,
            decimals,
            mintAuthority: payer.address,
            freezeAuthority: null,
        }),
    );

    const tokenAccount = await generateKeyPairSigner();
    await sendExpectSuccess({
        programAddress,
        accounts: [
            writableSigner(tokenAccount),
            { address: mint.address, role: AccountRole.READONLY },
            ...(owner ? [{ address: owner, role: AccountRole.READONLY as const }] : []),
            writableSigner(payer),
            ...programs,
        ],
        data: new Uint8Array([selector]),
    });

    const account = svm.getAccount(tokenAccount.address);
    if (!account?.exists) throw new Error('Token account not found');
    assert.equal(account.programAddress, TOKEN_2022_PROGRAM_ADDRESS);
    return { ...ctx, mint, decimals, tokenAccount, account };
}
