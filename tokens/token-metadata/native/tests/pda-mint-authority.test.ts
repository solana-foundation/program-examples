import { SYSVAR_RENT_ADDRESS } from '@solana/sysvars';
import {
    generateKeyPairSigner,
    getStructDecoder,
    getOptionDecoder,
    getU8Decoder,
    getU64Decoder,
    unwrapOption,
} from '@solana/kit';
import { SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { getMintDecoder, getTokenDecoder, TOKEN_PROGRAM_ADDRESS } from '@solana-program/token';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { asset, fields, METAPLEX, programs, readonly, setup, signer, writable } from './helpers.ts';

describe('Stored mint authority PDA', () => {
    it('Rejects trailing data and stores the canonical bump in the new authority', async () => {
        const { payer, programAddress, authority, send, execute, read } = await setup();
        const [pda, bump] = await authority();
        const accounts = [writable(pda), signer(payer), readonly(SYSTEM_PROGRAM_ADDRESS)];
        assert.instanceOf(await send(accounts, [1, bump]), FailedTransactionMetadata);
        await execute(accounts, [1]);
        assert.deepEqual(Array.from(read(pda, programAddress)), [bump]);
    });

    it('Requires an initialized PDA before creating a mint', async () => {
        const { payer, authority, send, svm } = await setup();
        const [pda] = await authority();
        const { mint, metadata } = await asset(payer.address);
        const result = await send(
            [
                signer(mint),
                readonly(pda),
                writable(metadata),
                signer(payer),
                readonly(SYSVAR_RENT_ADDRESS),
                readonly(SYSTEM_PROGRAM_ADDRESS),
                readonly(TOKEN_PROGRAM_ADDRESS),
                readonly(METAPLEX),
            ],
            [2, ...fields.encode({ name: 'Example NFT', symbol: 'NFT', uri: '' })],
        );
        assert(result instanceof FailedTransactionMetadata);
        assert.include(result.err().toString(), 'InvalidAccountData');
        assert.isFalse(svm.getAccount(mint.address).exists);
    });

    it('Creates a PDA mint and lets only the original payer mint its NFT', async () => {
        const { payer, svm, authority, execute, send, read, metadata } = await setup();
        const [pda] = await authority();
        await execute([writable(pda), signer(payer), readonly(SYSTEM_PROGRAM_ADDRESS)], [1]);
        const nft = await asset(payer.address);
        const args = fields.encode({ name: 'Example NFT', symbol: 'NFT', uri: 'https://example.com/nft.json' });
        await execute(
            [
                signer(nft.mint),
                readonly(pda),
                writable(nft.metadata),
                signer(payer),
                readonly(SYSVAR_RENT_ADDRESS),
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
        assert.equal(unwrapOption(mint().freezeAuthority), nft.edition);
        const edition = read(nft.edition, METAPLEX);
        // MasterEditionV2 stores its key, current supply and optional maximum supply.
        const decoded = getStructDecoder([
            ['key', getU8Decoder()],
            ['supply', getU64Decoder()],
            ['maxSupply', getOptionDecoder(getU64Decoder())],
        ]).decode(edition);
        assert.equal(decoded.key, 6);
        assert.equal(decoded.supply, 0n);
        assert.equal(unwrapOption(decoded.maxSupply), 1n);
    });
});
