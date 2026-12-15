import { generateKeyPairSigner } from '@solana/kit';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { address, initial, job, location, region, setup, work } from './helpers.ts';

describe('Address data', () => {
    it('Creates a rent-exempt profile, reads the address and updates it in place', async () => {
        const { svm, user, apply, read } = await setup();
        const balance = svm.getBalance(user.address)!;
        await apply(0, address.encode(initial));
        const account = read();
        assert.equal(account.data.length, 49);
        assert.equal(account.lamports, svm.minimumBalanceForRentExemption(49n));
        assert.equal(balance - svm.getBalance(user.address)!, account.lamports);
        assert.deepEqual(address.decode(account.data), initial);

        const updated = { ...initial, houseNumber: 42 };
        await apply(1, address.encode(updated));
        assert.deepEqual(address.decode(read().data), updated);
        assert.equal(read().lamports, account.lamports);
    });

    it('Rejects unknown instructions, malformed data and duplicate creation', async () => {
        const { svm, apply, read, send } = await setup();
        const data = address.encode(initial);
        await apply(0, data);
        svm.expireBlockhash();
        for (const [tag, payload] of [
            [0, data],
            [1, [1]],
            [2, []],
            [3, []],
            [4, [1]],
            [255, []],
        ] as const) {
            assert.instanceOf(await send(tag, payload), FailedTransactionMetadata);
        }
        assert.deepEqual(address.decode(read().data), initial);
    });

    it('Requires the matching user signature for every state change', async () => {
        const { user, send, read, apply } = await setup();
        const other = await generateKeyPairSigner();
        const create = address.encode(initial);
        assert.instanceOf(await send(0, create, user, false), FailedTransactionMetadata);
        await apply(0, create);
        for (const [tag, data] of [
            [1, address.encode({ ...initial, houseNumber: 3 })],
            [2, region.encode(location)],
            [3, work.encode(job)],
            [4, []],
        ] as const) {
            if (tag === 3) await apply(2, region.encode(location));
            const before = read();
            assert.instanceOf(await send(tag, data, other), FailedTransactionMetadata);
            assert.instanceOf(await send(tag, data, user, false), FailedTransactionMetadata);
            assert.deepEqual(read().data, before.data);
            assert.equal(read().lamports, before.lamports);
        }
    });
});
