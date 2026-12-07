use ark_bls12_381::{Bls12_381, Fr};
use ark_crypto_primitives::{
    crh::{
        poseidon::{
            constraints::{CRHGadget, CRHParametersVar},
            CRH,
        },
        CRHScheme, CRHSchemeGadget,
    },
    sponge::poseidon::{find_poseidon_ark_and_mds, PoseidonConfig},
};
use ark_ec::short_weierstrass::{Affine, SWCurveConfig};
use ark_ff::{BigInteger, Field, PrimeField};
use ark_groth16::Groth16;
use ark_r1cs_std::{alloc::AllocVar, eq::EqGadget, fields::fp::FpVar};
use ark_relations::{
    lc,
    r1cs::{ConstraintSynthesizer, ConstraintSystem, ConstraintSystemRef, SynthesisError, Variable},
};
use ark_snark::SNARK;
use ark_std::rand::{rngs::StdRng, SeedableRng};

/// Poseidon parameters for the BLS12-381 scalar field: width 3, x^5, 8 full and 57 partial
/// rounds, constants from the Grain LFSR.
fn poseidon_config() -> PoseidonConfig<Fr> {
    let (ark, mds) = find_poseidon_ark_and_mds::<Fr>(Fr::MODULUS_BIT_SIZE as u64, 2, 8, 57, 0);
    PoseidonConfig::new(8, 57, 5, mds, ark, 2, 1)
}

/// Proves `x · y` and `x + y`, takes the two address halves as public
/// inputs, and constrains the private `address_hash` to their Poseidon hash. `address_hash`
/// stands in for wherever a real circuit uses the result, such as a Merkle leaf.
struct BoundMulAdd {
    x: Fr,
    y: Fr,
    halves: [Fr; 2],
    address_hash: Fr,
}

impl ConstraintSynthesizer<Fr> for BoundMulAdd {
    fn generate_constraints(self, cs: ConstraintSystemRef<Fr>) -> Result<(), SynthesisError> {
        let product = cs.new_input_variable(|| Ok(self.x * self.y))?;
        let sum = cs.new_input_variable(|| Ok(self.x + self.y))?;
        let halves = self.halves.map(|half| FpVar::new_input(cs.clone(), || Ok(half)));
        let halves = [halves[0].clone()?, halves[1].clone()?];
        let x = cs.new_witness_variable(|| Ok(self.x))?;
        let y = cs.new_witness_variable(|| Ok(self.y))?;
        cs.enforce_constraint(lc!() + x, lc!() + y, lc!() + product)?;
        cs.enforce_constraint(lc!() + x + y, lc!() + Variable::One, lc!() + sum)?;

        let config = CRHParametersVar::new_constant(cs.clone(), poseidon_config())?;
        let hashed = CRHGadget::evaluate(&config, &halves)?;
        let address_hash = FpVar::new_witness(cs, || Ok(self.address_hash))?;
        address_hash.enforce_equal(&hashed)
    }
}

fn poseidon(halves: [Fr; 2]) -> Fr {
    CRH::evaluate(&poseidon_config(), halves).unwrap()
}

/// Big-endian base-field limbs, highest extension coefficient first (Zcash uncompressed, no flags set).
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

fn verifying_key(vk: &ark_groth16::VerifyingKey<Bls12_381>) -> Vec<u8> {
    let mut bytes = point(&vk.alpha_g1);
    for g2 in [vk.beta_g2, vk.gamma_g2, vk.delta_g2] {
        bytes.extend(point(&g2));
    }
    for ic in &vk.gamma_abc_g1 {
        bytes.extend(point(ic));
    }
    bytes
}

fn proof(proof: &ark_groth16::Proof<Bls12_381>) -> Vec<u8> {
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
    let halves = address_halves(&SIGNER);
    let derived = halves.concat();
    let [first, second] = halves.map(|half| Fr::from_be_bytes_mod_order(&half));

    let circuit = |halves| BoundMulAdd { x, y, halves, address_hash: poseidon(halves) };
    let (pk, vk) = Groth16::<Bls12_381>::circuit_specific_setup(circuit([first, second]), &mut rng).unwrap();
    let bound = Groth16::<Bls12_381>::prove(&pk, circuit([first, second]), &mut rng).unwrap();
    let swapped = Groth16::<Bls12_381>::prove(&pk, circuit([second, first]), &mut rng).unwrap();
    assert!(Groth16::<Bls12_381>::verify(&vk, &[x * y, x + y, first, second], &bound).unwrap());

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
fn circuit_constrains_the_address_hash() {
    let halves = address_halves(&SIGNER).map(|half| Fr::from_be_bytes_mod_order(&half));
    let satisfied = |address_hash| {
        let cs = ConstraintSystem::<Fr>::new_ref();
        let circuit = BoundMulAdd { x: Fr::from(3u64), y: Fr::from(5u64), halves, address_hash };
        circuit.generate_constraints(cs.clone()).unwrap();
        cs.is_satisfied().unwrap()
    };
    assert!(satisfied(poseidon(halves)));
    assert!(!satisfied(poseidon(halves) + Fr::from(1u64)));
}

/// `poseidonperm_x5_255_3` from the Poseidon reference implementation: the permutation of
/// `[0, 1, 2]`, whose second element is the hash of `[1, 2]`.
#[test]
fn poseidon_config_matches_the_reference_vector() {
    let hash = CRH::evaluate(&poseidon_config(), [Fr::from(1u64), Fr::from(2u64)]).unwrap();
    let expected = "51f3e312c95343a896cfd8945ea82ba956c1118ce9b9859b6ea56637b4b1ddc4";
    assert_eq!(hex(&hash.into_bigint().to_bytes_be()), expected);
}

#[test]
fn vectors_are_current() {
    check("bls12_381", vectors());
}
