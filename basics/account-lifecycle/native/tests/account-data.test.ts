import { generateKeyPairSigner, lamports } from '@solana/kit';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { address, initial, instruction, job, layout, location, region, setup, work } from './helpers.ts';

describe('Address data', () => {
    it('Funds only the shortfall for a prefunded PDA and stores the Borsh address', async () => {
        const { svm, user, profile, apply, read } = await setup();
        const prefund = svm.minimumBalanceForRentExemption(0n);
        svm.airdrop(profile, lamports(prefund));
        const balance = svm.getBalance(user.address)!;
        const data = address.encode(initial);
        await apply(instruction.create, data);
        const account = read();
        assert.equal(account.data.length, 1 + data.length);
        assert.equal(account.data[0], layout.address);
        assert.deepEqual(address.decode(account.data, 1), initial);
        assert.equal(account.lamports, svm.minimumBalanceForRentExemption(BigInt(1 + data.length)));
        assert.equal(balance - svm.getBalance(user.address)!, account.lamports - prefund);
    });

    it('Rejects duplicate creation, unknown instructions and malformed data', async () => {
        const { apply, read, send } = await setup();
        const data = address.encode(initial);
        await apply(instruction.create, data);
        for (const [tag, payload] of [
            [instruction.create, data],
            [instruction.reallocAddress, [1]],
            [instruction.close, [0]],
            [255, []],
        ] as const) {
            assert.instanceOf(await send(tag, payload), FailedTransactionMetadata);
        }
        assert.deepEqual(address.decode(read().data, 1), initial);
    });

    it('Requires the matching signer for every state change', async () => {
        const { user, send, read, apply } = await setup();
        const other = await generateKeyPairSigner();
        const data = address.encode(initial);
        assert.instanceOf(await send(instruction.create, data, user, false), FailedTransactionMetadata);
        await apply(instruction.create, data);
        for (const [tag, payload] of [
            [instruction.reallocAddress, region.encode(location)],
            [instruction.reallocWork, work.encode(job)],
            [instruction.close, []],
        ] as const) {
            if (tag === instruction.reallocWork) await apply(instruction.reallocAddress, region.encode(location));
            const before = read();
            const wrongUser = await send(tag, payload, other);
            assert(wrongUser instanceof FailedTransactionMetadata);
            assert.include(wrongUser.err().toString(), 'InvalidSeeds');
            const unsigned = await send(tag, payload, user, false);
            assert(unsigned instanceof FailedTransactionMetadata);
            assert.include(unsigned.err().toString(), 'MissingRequiredSignature');
            assert.deepEqual(read().data, before.data);
            assert.equal(read().lamports, before.lamports);
        }
    });
});
