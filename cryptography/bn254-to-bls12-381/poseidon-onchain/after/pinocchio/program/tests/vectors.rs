use ark_bls12_381::Fr;
use ark_crypto_primitives::{
    crh::{poseidon::CRH, CRHScheme},
    sponge::poseidon::{find_poseidon_ark_and_mds, PoseidonConfig},
};
use ark_ff::{BigInteger, PrimeField, UniformRand};
use poseidon_onchain_bls12_381_pinocchio_program::poseidon;

/// The arkworks Poseidon CRH with the parameters `poseidon::hash` uses.
fn reference(first: &[u8; 32], second: &[u8; 32]) -> [u8; 32] {
    let (ark, mds) = find_poseidon_ark_and_mds::<Fr>(Fr::MODULUS_BIT_SIZE as u64, 2, 8, 57, 0);
    let config = PoseidonConfig::new(8, 57, 5, mds, ark, 2, 1);
    let inputs = [first, second].map(|x| Fr::from_be_bytes_mod_order(x));
    CRH::evaluate(&config, inputs).unwrap().into_bigint().to_bytes_be().try_into().unwrap()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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
    let mut value = [0u8; 32];
    value[31] = 42;
    let salt: [u8; 32] = core::array::from_fn(|i| i as u8 + 1);
    format!(
        "{{\n    \"value\": \"{}\",\n    \"salt\": \"{}\",\n    \"commitment\": \"{}\"\n}}\n",
        hex(&value),
        hex(&salt),
        hex(&reference(&value, &salt)),
    )
}

/// `poseidonperm_x5_255_3` from the Poseidon reference implementation: the permutation of
/// `[0, 1, 2]`, whose second element is the hash of `[1, 2]`.
#[test]
fn poseidon_matches_the_reference_vector() {
    let (mut one, mut two) = ([0u8; 32], [0u8; 32]);
    (one[31], two[31]) = (1, 2);
    let expected = "51f3e312c95343a896cfd8945ea82ba956c1118ce9b9859b6ea56637b4b1ddc4";
    assert_eq!(hex(&poseidon::hash(&[one, two]).unwrap()), expected);
    assert_eq!(hex(&reference(&one, &two)), expected);
}

#[test]
fn poseidon_matches_arkworks_at_the_field_edges() {
    let mut p_minus_one = poseidon::MODULUS;
    p_minus_one[31] -= 1;
    for inputs in [[[0u8; 32], [0u8; 32]], [p_minus_one, p_minus_one]] {
        assert_eq!(poseidon::hash(&inputs).unwrap(), reference(&inputs[0], &inputs[1]));
    }
}

#[test]
fn poseidon_matches_arkworks() {
    let mut rng = ark_std::test_rng();
    for _ in 0..100 {
        let [first, second]: [[u8; 32]; 2] =
            core::array::from_fn(|_| Fr::rand(&mut rng).into_bigint().to_bytes_be().try_into().unwrap());
        assert_eq!(poseidon::hash(&[first, second]).unwrap(), reference(&first, &second));
    }
}

#[test]
fn vectors_are_current() {
    check("bls12_381", vectors());
}
