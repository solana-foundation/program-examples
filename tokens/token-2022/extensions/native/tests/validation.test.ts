import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { Selector, sendMint } from './helpers.ts';

describe('Mint instruction validation', () => {
    it('Rejects unknown selectors, malformed data and fees that overflow a u64', async () => {
        for (const data of [
            [255, 9],
            [Selector.TransferFee],
            [Selector.NonTransferable, 9, 0],
            [Selector.TransferFee, 19],
        ]) {
            const { result, svm, mint } = await sendMint(data);
            assert.instanceOf(result, FailedTransactionMetadata);
            assert.isFalse(svm.getAccount(mint.address).exists);
        }
    });
});
