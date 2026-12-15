import { lamports } from '@solana/kit';
import { assert } from 'chai';
import { address, initial, job, location, region, setup, work } from './helpers.ts';

describe('Closing the profile', () => {
    it('Returns both rent and extra lamports sent directly to the profile', async () => {
        const { svm, user, profile, apply, read } = await setup();
        await apply(0, address.encode(initial));
        const rent = read().lamports;
        const extra = lamports(5_000_000n);
        svm.airdrop(profile, extra);
        assert.equal(read().lamports, rent + extra);

        const balance = svm.getBalance(user.address)!;
        await apply(4);
        assert.equal(svm.getBalance(user.address)! - balance, rent + extra);
        assert.isFalse(svm.getAccount(profile).exists);
    });

    for (const size of [49, 61, 25]) {
        it(`Returns all lamports from a ${size}-byte profile and permits a fresh start`, async () => {
            const { svm, user, profile, apply, read } = await setup();
            await apply(0, address.encode(initial));
            if (size !== 49) await apply(2, region.encode(location));
            if (size === 25) await apply(3, work.encode(job));
            assert.equal(read().data.length, size);
            const balance = svm.getBalance(user.address)!;
            const refund = read().lamports;
            await apply(4);
            assert.equal(svm.getBalance(user.address)! - balance, refund);
            assert.isFalse(svm.getAccount(profile).exists);
            svm.expireBlockhash();
            await apply(0, address.encode(initial));
            assert.deepEqual(address.decode(read().data), initial);
        });
    }
});
