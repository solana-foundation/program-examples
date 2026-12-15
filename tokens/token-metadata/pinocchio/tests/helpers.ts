import {
    AccountRole,
    type Address,
    address,
    addDecoderSizePrefix,
    addEncoderSizePrefix,
    appendTransactionMessageInstruction,
    createTransactionMessage,
    generateKeyPairSigner,
    getAddressDecoder,
    getAddressEncoder,
    getArrayDecoder,
    getBooleanDecoder,
    getOptionDecoder,
    getProgramDerivedAddress,
    getStructDecoder,
    getStructEncoder,
    getU8Decoder,
    getU16Decoder,
    getU32Decoder,
    getU32Encoder,
    getUtf8Decoder,
    getUtf8Encoder,
    type Instruction,
    type KeyPairSigner,
    lamports,
    pipe,
    setTransactionMessageFeePayerSigner,
    signTransactionMessageWithSigners,
} from '@solana/kit';
import { SYSTEM_PROGRAM_ADDRESS } from '@solana-program/system';
import { ASSOCIATED_TOKEN_PROGRAM_ADDRESS, findAssociatedTokenPda, TOKEN_PROGRAM_ADDRESS } from '@solana-program/token';
import { assert } from 'chai';
import { FailedTransactionMetadata, LiteSVM } from 'litesvm';

export const METAPLEX = address('metaqbxxUerdq28cj1RbAWkYQm3ybzjb6a8bt518x1s');
export const writable = (address: Address) => ({ address, role: AccountRole.WRITABLE as const });
export const readonly = (address: Address) => ({ address, role: AccountRole.READONLY as const });
export const signer = (signer: KeyPairSigner) => ({
    address: signer.address,
    role: AccountRole.WRITABLE_SIGNER as const,
    signer,
});

export const programs = [
    readonly(SYSTEM_PROGRAM_ADDRESS),
    readonly(TOKEN_PROGRAM_ADDRESS),
    readonly(ASSOCIATED_TOKEN_PROGRAM_ADDRESS),
    readonly(METAPLEX),
];

const string = addEncoderSizePrefix(getUtf8Encoder(), getU32Encoder());
export const fields = getStructEncoder([
    ['name', string],
    ['symbol', string],
    ['uri', string],
]);

// Decode the Metaplex metadata prefix through the optional collection reference.
const text = addDecoderSizePrefix(getUtf8Decoder(), getU32Decoder());
const creator = getStructDecoder([
    ['address', getAddressDecoder()],
    ['verified', getBooleanDecoder()],
    ['share', getU8Decoder()],
]);
const metadataDecoder = getStructDecoder([
    ['key', getU8Decoder()],
    ['updateAuthority', getAddressDecoder()],
    ['mint', getAddressDecoder()],
    ['name', text],
    ['symbol', text],
    ['uri', text],
    ['fee', getU16Decoder()],
    ['creators', getOptionDecoder(getArrayDecoder(creator))],
    ['primarySale', getBooleanDecoder()],
    ['mutable', getBooleanDecoder()],
    ['editionNonce', getOptionDecoder(getU8Decoder())],
    ['standard', getOptionDecoder(getU8Decoder())],
    [
        'collection',
        getOptionDecoder(
            getStructDecoder([
                ['verified', getBooleanDecoder()],
                ['key', getAddressDecoder()],
            ]),
        ),
    ],
]);

export async function asset(owner: Address) {
    const mint = await generateKeyPairSigner();
    const encode = getAddressEncoder();
    const seeds = ['metadata', encode.encode(METAPLEX), encode.encode(mint.address)];
    const [metadata] = await getProgramDerivedAddress({ programAddress: METAPLEX, seeds });
    const [edition] = await getProgramDerivedAddress({ programAddress: METAPLEX, seeds: [...seeds, 'edition'] });
    const [destination] = await findAssociatedTokenPda({
        owner,
        mint: mint.address,
        tokenProgram: TOKEN_PROGRAM_ADDRESS,
    });
    return { mint, metadata, edition, destination };
}

export async function setup() {
    const svm = new LiteSVM();
    const programAddress = (await generateKeyPairSigner()).address;
    svm.addProgramFromFile(programAddress, 'tests/fixtures/token_metadata_pinocchio_program.so');
    svm.addProgramFromFile(METAPLEX, 'tests/fixtures/token_metadata.so');
    const payer = await generateKeyPairSigner();
    svm.airdrop(payer.address, lamports(10_000_000_000n));

    function authority(prefix: string) {
        return getProgramDerivedAddress({ programAddress, seeds: [prefix, getAddressEncoder().encode(payer.address)] });
    }

    async function send(accounts: Instruction['accounts'], data: number[]) {
        const ix = { programAddress, accounts, data: new Uint8Array(data) };
        const message = pipe(
            createTransactionMessage({ version: 0 }),
            m => setTransactionMessageFeePayerSigner(payer, m),
            m => svm.setTransactionMessageLifetimeUsingLatestBlockhash(m),
            m => appendTransactionMessageInstruction(ix, m),
        );
        return svm.sendTransaction(await signTransactionMessageWithSigners(message));
    }

    async function execute(accounts: Instruction['accounts'], data: number[]) {
        const result = await send(accounts, data);
        if (result instanceof FailedTransactionMetadata) throw new Error(result.toString());
    }

    function read(address: Address, owner: Address) {
        const account = svm.getAccount(address);
        assert(account.exists, 'expected account ' + address);
        assert.equal(account.programAddress, owner);
        return account.data;
    }

    function metadata(address: Address) {
        return metadataDecoder.decode(read(address, METAPLEX));
    }

    return { svm, programAddress, payer, authority, send, execute, read, metadata };
}
