use ark_bn254::Fr;
use light_poseidon::{Poseidon, PoseidonBytesHasher};

/// The value `sol_poseidon(Bn254X5, BigEndian, [first, second])` returns on chain.
fn poseidon(first: &[u8; 32], second: &[u8; 32]) -> [u8; 32] {
    Poseidon::<Fr>::new_circom(2).unwrap().hash_bytes_be(&[first, second]).unwrap()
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
        hex(&poseidon(&value, &salt)),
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
