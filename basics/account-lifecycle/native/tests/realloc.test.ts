import { lamports } from '@solana/kit';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { address, initial, instruction, job, layout, location, region, setup, work } from './helpers.ts';

describe('Realloc', () => {
    it('Preserves the address during growth and refunds excess rent after shrinking', async () => {
        const { svm, user, apply, read } = await setup();
        await apply(instruction.create, address.encode(initial));
        const balance = svm.getBalance(user.address)!;
        const original = read();
        await apply(instruction.reallocAddress, region.encode(location));
        const extended = read();
        assert.equal(extended.data[0], layout.extended);
        assert.equal(extended.data.length, original.data.length + region.encode(location).length);
        assert.deepEqual(address.decode(extended.data, 1), initial);
        assert.deepEqual(region.decode(extended.data, original.data.length), location);
        assert.equal(extended.lamports, svm.minimumBalanceForRentExemption(BigInt(extended.data.length)));
        assert.equal(balance - svm.getBalance(user.address)!, extended.lamports - original.lamports);

        await apply(instruction.reallocWork, work.encode(job));
        const smaller = read();
        assert.equal(smaller.data[0], layout.work);
        assert.equal(smaller.data.length, 1 + work.encode(job).length);
        assert.isBelow(smaller.data.length, extended.data.length);
        assert.deepEqual(work.decode(smaller.data, 1), job);
        assert.equal(smaller.lamports, svm.minimumBalanceForRentExemption(BigInt(smaller.data.length)));
        assert.equal(svm.getBalance(user.address)! - balance, original.lamports - smaller.lamports);
    });

    it('Changes the layout tag without moving lamports when both records have the same size', async () => {
        const { svm, user, apply, send, read } = await setup();
        await apply(instruction.create, address.encode(initial));
        await apply(instruction.reallocAddress, region.encode(location));
        const extended = read();
        const balance = svm.getBalance(user.address);
        const sameSizeJob = { ...job, company: 'Solana Beach Research Group' };
        const payload = work.encode(sameSizeJob);
        assert.equal(extended.data[0], layout.extended);
        assert.equal(payload.length + 1, extended.data.length);

        await apply(instruction.reallocWork, payload);
        const updated = read();
        assert.equal(updated.data.length, extended.data.length);
        assert.equal(updated.data[0], layout.work);
        assert.deepEqual(work.decode(updated.data, 1), sameSizeJob);
        assert.equal(updated.lamports, extended.lamports);
        assert.equal(svm.getBalance(user.address), balance);

        const retry = await send(instruction.reallocWork, payload);
        assert(retry instanceof FailedTransactionMetadata);
        assert.include(retry.err().toString(), 'InvalidAccountData');
    });

    it('Uses existing funds when rent is already covered', async () => {
        const { svm, profile, user, apply, read } = await setup();
        await apply(instruction.create, address.encode(initial));
        svm.airdrop(profile, lamports(5_000_000n));
        const balance = svm.getBalance(user.address);
        const funds = read().lamports;
        await apply(instruction.reallocAddress, region.encode(location));
        assert.equal(svm.getBalance(user.address), balance);
        assert.equal(read().lamports, funds);
    });

    it('Rejects out-of-order layout changes', async () => {
        const { apply, send } = await setup();
        await apply(instruction.create, address.encode(initial));
        assert.instanceOf(await send(instruction.reallocWork, work.encode(job)), FailedTransactionMetadata);
        await apply(instruction.reallocAddress, region.encode(location));
        assert.instanceOf(await send(instruction.reallocAddress, region.encode(location)), FailedTransactionMetadata);
    });
});
