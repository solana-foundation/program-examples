import { assert } from 'chai';
import { createExtendedMint, Selector } from './helpers.ts';

const EXTENDED_MINT_SIZE = 170;

describe('Token-2022 Non-Transferable (Pinocchio)', () => {
    it('Creates a Token-2022 non-transferable mint', async () => {
        const decimals = 9;
        const { extensions } = await createExtendedMint(Selector.NonTransferable, decimals, EXTENDED_MINT_SIZE);

        const nonTransferable = extensions.find(e => e.__kind === 'NonTransferable');
        assert.isDefined(nonTransferable, 'NonTransferable extension not found on the mint');
    });
});
