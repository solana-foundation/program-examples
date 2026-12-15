import { generateKeyPairSigner, unwrapOption } from '@solana/kit';
import { SYSVAR_INSTRUCTIONS_ADDRESS } from '@solana/sysvars';
import { SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { getTokenDecoder, TOKEN_PROGRAM_ADDRESS } from '@solana-program/token';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { asset, METAPLEX, programs, readonly, setup, signer, writable } from './helpers.ts';

describe('NFT collections', () => {
    it('Creates a collection, mints a member and verifies it with the collection authority', async () => {
        const { payer, authority, execute, send, read, metadata } = await setup();
        const [pda] = await authority('authority');
        const collection = await asset(payer.address);
        const member = await asset(payer.address);

        await execute(
            [
                signer(payer),
                signer(collection.mint),
                readonly(pda),
                writable(collection.metadata),
                writable(collection.edition),
                writable(collection.destination),
                ...programs,
            ],
            [4],
        );
        assert.equal(metadata(collection.metadata).name, 'DummyCollection');
        await execute(
            [
                signer(payer),
                signer(member.mint),
                readonly(pda),
                writable(member.metadata),
                writable(member.edition),
                writable(member.destination),
                readonly(collection.mint.address),
                ...programs,
            ],
            [5],
        );
        assert.equal(metadata(member.metadata).name, 'Mint Test');
        for (const nft of [collection, member]) {
            read(nft.mint.address, TOKEN_PROGRAM_ADDRESS);
            read(nft.edition, METAPLEX);
            const token = getTokenDecoder().decode(read(nft.destination, TOKEN_PROGRAM_ADDRESS));
            assert.equal(token.amount, 1n);
            assert.equal(token.mint, nft.mint.address);
            const state = metadata(nft.metadata);
            assert.equal(state.updateAuthority, pda);
            assert.deepEqual(unwrapOption(state.creators), [{ address: pda, verified: true, share: 100 }]);
        }

        const membership = () => unwrapOption(metadata(member.metadata).collection);
        assert.deepEqual(membership(), { verified: false, key: collection.mint.address });
        const accounts = [
            readonly(pda),
            writable(member.metadata),
            readonly(collection.mint.address),
            writable(collection.metadata),
            readonly(collection.edition),
            readonly(SYSTEM_PROGRAM_ADDRESS),
            readonly(SYSVAR_INSTRUCTIONS_ADDRESS),
            readonly(METAPLEX),
        ];
        const other = await generateKeyPairSigner();
        const denied = await send([signer(other), ...accounts], [6]);
        assert.instanceOf(denied, FailedTransactionMetadata);
        assert.include(denied.err().toString(), 'InvalidSeeds');
        assert.isFalse(membership()?.verified);
        await execute([signer(payer), ...accounts], [6]);
        assert.deepEqual(membership(), { verified: true, key: collection.mint.address });
    });
});
