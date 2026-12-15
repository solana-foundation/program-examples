import { SYSVAR_RENT_ADDRESS } from '@solana/sysvars';
import { generateKeyPairSigner, unwrapOption } from '@solana/kit';
import { SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { getMintDecoder, TOKEN_PROGRAM_ADDRESS } from '@solana-program/token';
import { assert } from 'chai';
import { FailedTransactionMetadata } from 'litesvm';
import { asset, fields, METAPLEX, readonly, setup, signer, writable } from './helpers.ts';

describe('Wallet mint authority', () => {
    for (const [name, symbol, decimals] of [
        ['Solana Gold', 'GOLDSOL', 9],
        ['Example NFT', 'NFT', 0],
    ] as const) {
        it(`Creates ${name} with immutable metadata and ${decimals} decimals`, async () => {
            const { payer, execute, read, metadata } = await setup();
            const wallet = await generateKeyPairSigner();
            const token = await asset(payer.address);
            const uri = 'https://example.com/token.json';
            await execute(
                [
                    signer(token.mint),
                    signer(wallet),
                    writable(token.metadata),
                    signer(payer),
                    readonly(SYSVAR_RENT_ADDRESS),
                    readonly(SYSTEM_PROGRAM_ADDRESS),
                    readonly(TOKEN_PROGRAM_ADDRESS),
                    readonly(METAPLEX),
                ],
                [0, ...fields.encode({ name, symbol, uri }), decimals],
            );

            const mint = getMintDecoder().decode(read(token.mint.address, TOKEN_PROGRAM_ADDRESS));
            assert.isTrue(mint.isInitialized);
            assert.equal(mint.decimals, decimals);
            assert.equal(unwrapOption(mint.freezeAuthority), wallet.address);
            assert.equal(unwrapOption(mint.mintAuthority), wallet.address);
            const state = metadata(token.metadata);
            assert.equal(state.name, name);
            assert.equal(state.symbol, symbol);
            assert.equal(state.uri, uri);
            assert.equal(state.mint, token.mint.address);
            assert.equal(state.updateAuthority, wallet.address);
            assert.isFalse(state.mutable);
        });
    }

    it('Rejects malformed strings, trailing data and unknown selectors without creating the mint', async () => {
        const { payer, svm, send } = await setup();
        const { mint, metadata } = await asset(payer.address);
        const args = fields.encode({ name: 'Gold', symbol: 'GLD', uri: '' });
        for (const data of [
            [0, 9],
            [0, ...args, 9, 0],
            [0, ...fields.encode({ name: 'x'.repeat(33), symbol: 'X', uri: '' }), 9],
            [255],
        ]) {
            const result = await send(
                [
                    signer(mint),
                    readonly(payer.address),
                    writable(metadata),
                    signer(payer),
                    readonly(SYSVAR_RENT_ADDRESS),
                    readonly(SYSTEM_PROGRAM_ADDRESS),
                    readonly(TOKEN_PROGRAM_ADDRESS),
                    readonly(METAPLEX),
                ],
                data,
            );
            assert.instanceOf(result, FailedTransactionMetadata);
            assert.include(result.err().toString(), 'InvalidInstructionData');
            assert.isFalse(svm.getAccount(mint.address).exists);
        }
    });
});
