import { address, generateKeyPairSigner, unwrapOption } from '@solana/kit';
import { getCreateAccountInstruction } from '@solana-program/system';
import {
    getInitializeAccount3Instruction,
    getMintToInstruction,
    getTokenDecoder,
    getTransferCheckedInstruction,
    TOKEN_2022_PROGRAM_ADDRESS,
} from '@solana-program/token-2022';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { createExtendedAccount, Selector } from './helpers.ts';

const MEMO_PROGRAM_ADDRESS = address('MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr');

describe('Token-2022 Memo Transfer (Pinocchio)', () => {
    it('Enables required incoming memos on the payer’s token account', async () => {
        const { mint, account, payer } = await createExtendedAccount(Selector.MemoTransfer);
        assert.equal(account.data.length, 171);
        const state = getTokenDecoder().decode(account.data);
        assert.equal(state.mint, mint.address);
        assert.equal(state.owner, payer.address);
        const memo = unwrapOption(state.extensions)?.find(e => e.__kind === 'MemoTransfer');
        assert.isTrue(memo?.requireIncomingTransferMemos);
    });

    it('Requires a memo immediately before an incoming transfer', async () => {
        const { svm, mint, decimals, payer, tokenAccount, send, sendExpectSuccess } = await createExtendedAccount(
            Selector.MemoTransfer,
        );
        const source = await generateKeyPairSigner();
        const space = 165n; // Plain source token account.
        await sendExpectSuccess(
            getCreateAccountInstruction({
                payer,
                newAccount: source,
                lamports: svm.minimumBalanceForRentExemption(space),
                space,
                programAddress: TOKEN_2022_PROGRAM_ADDRESS,
            }),
            getInitializeAccount3Instruction({ account: source.address, mint: mint.address, owner: payer.address }),
            getMintToInstruction({ mint: mint.address, token: source.address, mintAuthority: payer, amount: 100n }),
        );

        const transfer = getTransferCheckedInstruction({
            source: source.address,
            mint: mint.address,
            destination: tokenAccount.address,
            authority: payer,
            amount: 10n,
            decimals,
        });
        assert.instanceOf(await send(transfer), FailedTransactionMetadata);
        const memo = { programAddress: MEMO_PROGRAM_ADDRESS, accounts: [], data: new TextEncoder().encode('gm') };
        await sendExpectSuccess(memo, transfer);

        const destination = svm.getAccount(tokenAccount.address);
        if (!destination?.exists) throw new Error('Destination account not found');
        assert.equal(getTokenDecoder().decode(destination.data).amount, 10n);
    });
});
