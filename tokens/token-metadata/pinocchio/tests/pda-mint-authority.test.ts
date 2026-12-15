import { generateKeyPairSigner, unwrapOption } from '@solana/kit';
import { SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { getMintDecoder, getTokenDecoder, TOKEN_PROGRAM_ADDRESS } from '@solana-program/token';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { asset, fields, METAPLEX, programs, readonly, setup, signer, writable } from './helpers.ts';

describe('Stored mint authority PDA', () => {
    it('Validates the canonical bump and stores it in the new authority', async () => {
        const { payer, programAddress, authority, send, execute, read } = await setup();
        const [pda, bump] = await authority('mint_authority');
        const accounts = [writable(pda), signer(payer), readonly(SYSTEM_PROGRAM_ADDRESS)];
        assert.instanceOf(await send(accounts, [1, bump ^ 1]), FailedTransactionMetadata);
        await execute(accounts, [1, bump]);
        assert.deepEqual(Array.from(read(pda, programAddress)), [bump]);
    });

    it('Creates a PDA mint and lets only the original payer mint its NFT', async () => {
        const { payer, svm, authority, execute, send, read, metadata } = await setup();
        const [pda, bump] = await authority('mint_authority');
        await execute([writable(pda), signer(payer), readonly(SYSTEM_PROGRAM_ADDRESS)], [1, bump]);
        const nft = await asset(payer.address);
        const args = fields.encode({ name: 'Example NFT', symbol: 'NFT', uri: 'https://example.com/nft.json' });
        await execute(
            [
                signer(nft.mint),
                readonly(pda),
                writable(nft.metadata),
                signer(payer),
                readonly(SYSTEM_PROGRAM_ADDRESS),
                readonly(TOKEN_PROGRAM_ADDRESS),
                readonly(METAPLEX),
            ],
            [2, ...args],
        );
        const mint = () => getMintDecoder().decode(read(nft.mint.address, TOKEN_PROGRAM_ADDRESS));
        assert.equal(unwrapOption(mint().mintAuthority), pda);
        assert.equal(mint().decimals, 0);
        const state = metadata(nft.metadata);
        assert.equal(state.name, 'Example NFT');
        assert.equal(state.updateAuthority, pda);
        assert.isFalse(state.mutable);

        const other = await generateKeyPairSigner();
        const accounts = [
            writable(nft.mint.address),
            writable(nft.metadata),
            writable(nft.edition),
            readonly(pda),
            writable(nft.destination),
        ];
        const denied = await send([...accounts, signer(other), ...programs], [3]);
        assert.instanceOf(denied, FailedTransactionMetadata);
        assert.include(denied.err().toString(), 'InvalidSeeds');
        assert.isFalse(svm.getAccount(nft.destination).exists);
        assert.equal(mint().supply, 0n);

        await execute([...accounts, signer(payer), ...programs], [3]);
        const token = getTokenDecoder().decode(read(nft.destination, TOKEN_PROGRAM_ADDRESS));
        assert.equal(token.amount, 1n);
        assert.equal(token.owner, payer.address);
        assert.equal(mint().supply, 1n);
        assert.equal(unwrapOption(mint().mintAuthority), nft.edition);
        read(nft.edition, METAPLEX);
    });
});
