import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { Selector, setup } from './helpers.ts';

describe('Token-2022 instruction dispatch', () => {
    it('Rejects unknown selectors and malformed payloads before reading accounts', async () => {
        const { programAddress, send } = await setup();
        for (const bytes of [
            [],
            [255, 0],
            [Selector.TransferFee],
            [Selector.ImmutableOwner, 0],
            [Selector.NonTransferable, 9, 0],
        ]) {
            const result = await send({ programAddress, accounts: [], data: new Uint8Array(bytes) });
            assert.instanceOf(result, FailedTransactionMetadata);
            assert.include(result.err().toString(), 'InvalidInstructionData');
        }
    });
});
