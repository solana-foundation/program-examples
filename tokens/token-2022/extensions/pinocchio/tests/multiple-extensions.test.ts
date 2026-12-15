import { generateKeyPairSigner } from '@solana/kit';
import { assert } from 'chai';
import { createExtendedMint, Selector } from './helpers.ts';

const EXTENDED_MINT_SIZE = 206;

describe('Token-2022 Multiple Extensions (Pinocchio)', () => {
    it('Creates a Token-2022 mint with both close-authority and non-transferable extensions', async () => {
        const decimals = 9;
        const closeAuthority = await generateKeyPairSigner();
        const { extensions } = await createExtendedMint(
            Selector.MultipleExtensions,
            decimals,
            EXTENDED_MINT_SIZE,
            closeAuthority.address,
        );

        // MintCloseAuthority is present and points at the configured authority.
        const closeAuthorityExtension = extensions.find(e => e.__kind === 'MintCloseAuthority');
        if (closeAuthorityExtension?.__kind !== 'MintCloseAuthority') {
            throw new Error('MintCloseAuthority extension not found on the mint');
        }
        assert.equal(closeAuthorityExtension.closeAuthority, closeAuthority.address);

        // NonTransferable is present (it carries no configuration).
        const nonTransferableExtension = extensions.find(e => e.__kind === 'NonTransferable');
        if (nonTransferableExtension?.__kind !== 'NonTransferable') {
            throw new Error('NonTransferable extension not found on the mint');
        }
    });
});
