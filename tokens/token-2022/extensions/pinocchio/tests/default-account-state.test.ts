import { AccountState } from '@solana-program/token-2022';
import { assert } from 'chai';
import { createExtendedMint, Selector } from './helpers.ts';

const EXTENDED_MINT_SIZE = 171;

describe('Token-2022 Default Account State (Pinocchio)', () => {
    it('Creates a Token-2022 mint with a default account state', async () => {
        const decimals = 9;
        const { extensions } = await createExtendedMint(Selector.DefaultAccountState, decimals, EXTENDED_MINT_SIZE);

        const defaultStateExtension = extensions.find(e => e.__kind === 'DefaultAccountState');
        if (defaultStateExtension?.__kind !== 'DefaultAccountState') {
            throw new Error('DefaultAccountState extension not found on the mint');
        }

        // The program initializes the default state to `Frozen`, then updates it to
        // `Initialized`, so the final stored default is `Initialized`.
        assert.equal(defaultStateExtension.state, AccountState.Initialized);
    });
});
