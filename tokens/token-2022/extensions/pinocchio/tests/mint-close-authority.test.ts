import { generateKeyPairSigner } from '@solana/kit';
import { assert } from 'chai';
import { createExtendedMint, Selector } from './helpers.ts';

const EXTENDED_MINT_SIZE = 202;

describe('Token-2022 Mint Close Authority (Pinocchio)', () => {
    it('Creates a Token-2022 mint with a close authority', async () => {
        const decimals = 9;
        const closeAuthority = await generateKeyPairSigner();
        const { extensions } = await createExtendedMint(
            Selector.MintCloseAuthority,
            decimals,
            EXTENDED_MINT_SIZE,
            closeAuthority.address,
        );

        const closeAuthorityExtension = extensions.find(e => e.__kind === 'MintCloseAuthority');
        if (closeAuthorityExtension?.__kind !== 'MintCloseAuthority') {
            throw new Error('MintCloseAuthority extension not found on the mint');
        }

        // The configured close authority was stored in the extension.
        assert.equal(closeAuthorityExtension.closeAuthority, closeAuthority.address);
    });
});
