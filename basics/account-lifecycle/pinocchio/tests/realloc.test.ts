import { lamports } from '@solana/kit';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { address, initial, job, location, region, setup, work } from './helpers.ts';

describe('Reallocation', () => {
    it('Appends a region, preserves it on update, then shrinks to a work record and refunds rent', async () => {
        const { svm, user, apply, send, read } = await setup();
        await apply(0, address.encode(initial));
        const balance = svm.getBalance(user.address)!;
        const rent = read().lamports;
        await apply(2, region.encode(location));
        const extended = read();
        assert.equal(extended.data.length, 61);
        assert.equal(extended.lamports, svm.minimumBalanceForRentExemption(61n));
        assert.equal(balance - svm.getBalance(user.address)!, extended.lamports - rent);
        assert.deepEqual(address.decode(extended.data), initial);
        assert.deepEqual(region.decode(extended.data, 49), location);

        const updated = { ...initial, name: 'Jane' };
        await apply(1, address.encode(updated));
        assert.deepEqual(address.decode(read().data), updated);
        assert.deepEqual(region.decode(read().data, 49), location);

        await apply(3, work.encode(job));
        const smaller = read();
        assert.equal(smaller.data.length, 25);
        assert.deepEqual(work.decode(smaller.data), job);
        assert.equal(smaller.lamports, svm.minimumBalanceForRentExemption(25n));
        assert.equal(svm.getBalance(user.address)! - balance, rent - smaller.lamports);
        assert.instanceOf(await send(1, address.encode(initial)), FailedTransactionMetadata);
    });

    it('Uses surplus lamports for growth and refunds the full excess on shrink', async () => {
        const { svm, profile, user, apply, read } = await setup();
        await apply(0, address.encode(initial));
        svm.airdrop(profile, lamports(5_000_000n));
        const balance = svm.getBalance(user.address)!;
        const funds = read().lamports;
        assert.isTrue(funds > svm.minimumBalanceForRentExemption(61n));
        await apply(2, region.encode(location));
        assert.equal(svm.getBalance(user.address), balance);
        assert.equal(read().lamports, funds);
        assert.deepEqual(region.decode(read().data, 49), location);

        await apply(3, work.encode(job));
        const minimum = svm.minimumBalanceForRentExemption(25n);
        assert.equal(read().lamports, minimum);
        assert.equal(svm.getBalance(user.address)! - balance, funds - minimum);
    });

    it('Rejects shrinking before growth or growing twice', async () => {
        const { svm, apply, send } = await setup();
        await apply(0, address.encode(initial));
        assert.instanceOf(await send(3, work.encode(job)), FailedTransactionMetadata);
        await apply(2, region.encode(location));
        svm.expireBlockhash();
        assert.instanceOf(await send(2, region.encode(location)), FailedTransactionMetadata);
    });
});
