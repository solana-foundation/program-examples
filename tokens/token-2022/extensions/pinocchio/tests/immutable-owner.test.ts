import { generateKeyPairSigner, unwrapOption } from '@solana/kit';
import { AuthorityType, getSetAuthorityInstruction, getTokenDecoder } from '@solana-program/token-2022';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { createExtendedAccount, Selector } from './helpers.ts';

describe('Token-2022 Immutable Owner (Pinocchio)', () => {
    it('Creates a token account with a separate immutable owner', async () => {
        const owner = await generateKeyPairSigner();
        const { mint, account } = await createExtendedAccount(Selector.ImmutableOwner, owner.address);
        assert.equal(account.data.length, 170);
        const state = getTokenDecoder().decode(account.data);
        assert.equal(state.mint, mint.address);
        assert.equal(state.owner, owner.address);
        assert.isTrue(unwrapOption(state.extensions)?.some(e => e.__kind === 'ImmutableOwner'));
    });

    it('Rejects an owner change even when the owner signs', async () => {
        const owner = await generateKeyPairSigner();
        const { tokenAccount, send } = await createExtendedAccount(Selector.ImmutableOwner, owner.address);
        const newOwner = await generateKeyPairSigner();
        const result = await send(
            getSetAuthorityInstruction({
                owned: tokenAccount.address,
                owner,
                authorityType: AuthorityType.AccountOwner,
                newAuthority: newOwner.address,
            }),
        );
        assert.instanceOf(result, FailedTransactionMetadata);
    });
});
