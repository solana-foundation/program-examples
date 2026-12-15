import { assert } from 'chai';
import { createExtendedMint, Selector } from './helpers.ts';

const EXTENDED_MINT_SIZE = 278;

describe('Token-2022 Transfer Fee (Pinocchio)', () => {
    it('Creates a Token-2022 mint with a transfer fee config', async () => {
        const decimals = 9;
        // The program sets the max fee to 5 tokens, scaled by the mint's decimals.
        const expectedMaxFee = 5n * 10n ** BigInt(decimals);
        const { extensions, payer } = await createExtendedMint(Selector.TransferFee, decimals, EXTENDED_MINT_SIZE);

        const transferFeeExtension = extensions.find(e => e.__kind === 'TransferFeeConfig');
        if (transferFeeExtension?.__kind !== 'TransferFeeConfig') {
            throw new Error('TransferFeeConfig extension not found on the mint');
        }

        // Both authorities were set to the payer.
        assert.equal(transferFeeExtension.transferFeeConfigAuthority, payer.address);
        assert.equal(transferFeeExtension.withdrawWithheldAuthority, payer.address);

        // The program initializes the fee to 1% (100 bp), then updates it to 10%
        // (1000 bp), so the newer fee is scheduled at 10%.
        assert.equal(transferFeeExtension.olderTransferFee.transferFeeBasisPoints, 100);
        assert.equal(transferFeeExtension.newerTransferFee.transferFeeBasisPoints, 1000);
        assert.equal(transferFeeExtension.newerTransferFee.maximumFee, expectedMaxFee);
    });
});
