import { assert } from 'chai';
import { createExtendedMint, Selector } from './helpers.ts';

const EXTENDED_MINT_SIZE = 222;

describe('Token-2022 Interest Bearing (Pinocchio)', () => {
    it('Creates a Token-2022 mint with an interest bearing config', async () => {
        // Matches the anchor reference example's mint decimals.
        const decimals = 2;
        const { extensions, payer } = await createExtendedMint(Selector.InterestBearing, decimals, EXTENDED_MINT_SIZE);

        const interestBearingExtension = extensions.find(e => e.__kind === 'InterestBearingConfig');
        if (interestBearingExtension?.__kind !== 'InterestBearingConfig') {
            throw new Error('InterestBearingConfig extension not found on the mint');
        }

        // The payer was stored as the rate authority.
        assert.equal(interestBearingExtension.rateAuthority, payer.address);

        // The program initializes the rate to 0%, then updates it to 1% (100 bp),
        // so the current rate is the 1% one.
        assert.equal(interestBearingExtension.currentRate, 100);
    });
});
