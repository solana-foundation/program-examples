import { generateKeyPairSigner } from '@solana/kit';
import { assert } from 'chai';
import { createExtendedMint, Selector } from './helpers.ts';

const EXTENDED_MINT_SIZE = 202;

describe('Token-2022 Permanent Delegate (Pinocchio)', () => {
    it('Creates a Token-2022 mint with a permanent delegate', async () => {
        // Matches the anchor reference example's mint decimals.
        const decimals = 2;
        const permanentDelegate = await generateKeyPairSigner();
        const { extensions } = await createExtendedMint(
            Selector.PermanentDelegate,
            decimals,
            EXTENDED_MINT_SIZE,
            permanentDelegate.address,
        );

        const permanentDelegateExtension = extensions.find(e => e.__kind === 'PermanentDelegate');
        if (permanentDelegateExtension?.__kind !== 'PermanentDelegate') {
            throw new Error('PermanentDelegate extension not found on the mint');
        }

        // The configured permanent delegate was stored in the extension.
        assert.equal(permanentDelegateExtension.delegate, permanentDelegate.address);
    });
});
