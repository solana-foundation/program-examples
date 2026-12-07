use ark_bn254::{Bn254, Fr};
use ark_ec::short_weierstrass::{Affine, SWCurveConfig};
use ark_ff::{BigInteger, Field, PrimeField};
use ark_groth16::Groth16;
use ark_relations::{
    lc,
    r1cs::{ConstraintSynthesizer, ConstraintSystemRef, SynthesisError, Variable},
};
use ark_snark::SNARK;
use ark_std::rand::{rngs::StdRng, SeedableRng};
use light_poseidon::{Poseidon, PoseidonBytesHasher};

/// Proves `x · y` and `x + y`, and takes the address hash as a public input.
/// A real circuit would compute that hash from an address it is given privately; the copy into
/// `hash` stands in for wherever the circuit uses it.
struct BoundMulAdd {
    x: Fr,
    y: Fr,
    address_hash: Fr,
}

impl ConstraintSynthesizer<Fr> for BoundMulAdd {
    fn generate_constraints(self, cs: ConstraintSystemRef<Fr>) -> Result<(), SynthesisError> {
        let product = cs.new_input_variable(|| Ok(self.x * self.y))?;
        let sum = cs.new_input_variable(|| Ok(self.x + self.y))?;
        let address_hash = cs.new_input_variable(|| Ok(self.address_hash))?;
        let x = cs.new_witness_variable(|| Ok(self.x))?;
        let y = cs.new_witness_variable(|| Ok(self.y))?;
        let hash = cs.new_witness_variable(|| Ok(self.address_hash))?;
        cs.enforce_constraint(lc!() + x, lc!() + y, lc!() + product)?;
        cs.enforce_constraint(lc!() + x + y, lc!() + Variable::One, lc!() + sum)?;
        cs.enforce_constraint(lc!() + hash, lc!() + Variable::One, lc!() + address_hash)?;
        Ok(())
    }
}

/// The value `sol_poseidon(Bn254X5, BigEndian, [first, second])` returns on chain.
fn poseidon(first: &[u8; 32], second: &[u8; 32]) -> [u8; 32] {
    Poseidon::<Fr>::new_circom(2).unwrap().hash_bytes_be(&[first, second]).unwrap()
}

/// Big-endian base-field limbs, highest extension coefficient first (EIP-197).
fn point<P: SWCurveConfig>(p: &Affine<P>) -> Vec<u8> {
    [p.x, p.y]
        .iter()
        .flat_map(|coordinate| {
            let mut limbs: Vec<_> = coordinate.to_base_prime_field_elements().collect();
            limbs.reverse();
            limbs.into_iter().flat_map(|limb| limb.into_bigint().to_bytes_be())
        })
        .collect()
}

fn verifying_key(vk: &ark_groth16::VerifyingKey<Bn254>) -> Vec<u8> {
    let mut bytes = point(&vk.alpha_g1);
    for g2 in [vk.beta_g2, vk.gamma_g2, vk.delta_g2] {
        bytes.extend(point(&g2));
    }
    for ic in &vk.gamma_abc_g1 {
        bytes.extend(point(ic));
    }
    bytes
}

fn proof(proof: &ark_groth16::Proof<Bn254>) -> Vec<u8> {
    [point(&-proof.a), point(&proof.b), point(&proof.c)].concat()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn scalars(fields: &[Fr]) -> Vec<u8> {
    fields.iter().flat_map(|f| f.into_bigint().to_bytes_be()).collect()
}

/// The signer the tests derive from the private key bytes `[1; 32]`.
const SIGNER: [u8; 32] = [
    0x8a, 0x88, 0xe3, 0xdd, 0x74, 0x09, 0xf1, 0x95, 0xfd, 0x52, 0xdb, 0x2d, 0x3c, 0xba, 0x5d, 0x72, 0xca, 0x67, 0x09,
    0xbf, 0x1d, 0x94, 0x12, 0x1b, 0xf3, 0x74, 0x88, 0x01, 0xb4, 0x0f, 0x6f, 0x5c,
];

/// The two 16-byte halves of an address, as the program passes them: 32-byte big-endian scalars.
fn address_halves(address: &[u8; 32]) -> [[u8; 32]; 2] {
    let mut halves = [[0u8; 32]; 2];
    for (half, bytes) in halves.iter_mut().zip(address.chunks_exact(16)) {
        half[16..].copy_from_slice(bytes);
    }
    halves
}

fn check(name: &str, generated: String) {
    let path = format!("{}/../tests/vectors/{name}.json", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("UPDATE_VECTORS").is_some() {
        std::fs::write(&path, &generated).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap();
    assert_eq!(committed, generated, "{path} is stale, rerun with UPDATE_VECTORS=1");
}

fn vectors() -> String {
    let mut rng = StdRng::seed_from_u64(42);
    let (x, y) = (Fr::from(3u64), Fr::from(5u64));
    let [first, second] = address_halves(&SIGNER);
    let derived = poseidon(&first, &second);
    let address_hash = Fr::from_be_bytes_mod_order(&derived);
    let swapped_hash = Fr::from_be_bytes_mod_order(&poseidon(&second, &first));

    let circuit = |address_hash| BoundMulAdd { x, y, address_hash };
    let (pk, vk) = Groth16::<Bn254>::circuit_specific_setup(circuit(address_hash), &mut rng).unwrap();
    let bound = Groth16::<Bn254>::prove(&pk, circuit(address_hash), &mut rng).unwrap();
    let swapped = Groth16::<Bn254>::prove(&pk, circuit(swapped_hash), &mut rng).unwrap();
    assert!(Groth16::<Bn254>::verify(&vk, &[x * y, x + y, address_hash], &bound).unwrap());

    format!(
        "{{\n    \"verifyingKey\": \"{}\",\n    \"proof\": \"{}\",\n    \"proofSwappedHalves\": \"{}\",\n    \"publicInputs\": \"{}\",\n    \"signer\": \"{}\",\n    \"derivedInputs\": \"{}\"\n}}\n",
        hex(&verifying_key(&vk)),
        hex(&proof(&bound)),
        hex(&proof(&swapped)),
        hex(&scalars(&[x * y, x + y])),
        hex(&SIGNER),
        hex(&derived),
    )
}

#[test]
fn poseidon_matches_the_circom_vector() {
    let (mut one, mut two) = ([0u8; 32], [0u8; 32]);
    (one[31], two[31]) = (1, 2);
    assert_eq!(hex(&poseidon(&one, &two)), "115cc0f5e7d690413df64c6b9662e9cf2a3617f2743245519e19607a4417189a");
}

#[test]
fn vectors_are_current() {
    check("bn254", vectors());
}
