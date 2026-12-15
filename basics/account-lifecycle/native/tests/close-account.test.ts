import { assert } from 'chai';
import { address, initial, instruction, job, layout, location, region, setup, work } from './helpers.ts';

describe('Close account', () => {
    for (const [name, tag] of Object.entries(layout)) {
        it(`Refunds the full ${name} profile balance and allows recreation`, async () => {
            const { svm, user, profile, apply, read } = await setup();
            await apply(instruction.create, address.encode(initial));
            if (tag !== layout.address) await apply(instruction.reallocAddress, region.encode(location));
            if (tag === layout.work) await apply(instruction.reallocWork, work.encode(job));
            assert.equal(read().data[0], tag);
            const balance = svm.getBalance(user.address)!;
            const refund = read().lamports;
            await apply(instruction.close);
            assert.equal(svm.getBalance(user.address)! - balance, refund);
            assert.isFalse(svm.getAccount(profile).exists);
            await apply(instruction.create, address.encode(initial));
            assert.deepEqual(address.decode(read().data, 1), initial);
        });
    }
});
