use ark_bls12_381::{Bls12_381, Fr};
use ark_ec::short_weierstrass::{Affine, SWCurveConfig};
use ark_ff::{BigInteger, Field, PrimeField};
use ark_groth16::Groth16;
use ark_relations::{
    lc,
    r1cs::{ConstraintSynthesizer, ConstraintSystemRef, SynthesisError, Variable},
};
use ark_snark::SNARK;
use ark_std::rand::{rngs::StdRng, SeedableRng};

struct MulAdd<F> {
    x: F,
    y: F,
}

impl<F: PrimeField> ConstraintSynthesizer<F> for MulAdd<F> {
    fn generate_constraints(self, cs: ConstraintSystemRef<F>) -> Result<(), SynthesisError> {
        let product = cs.new_input_variable(|| Ok(self.x * self.y))?;
        let sum = cs.new_input_variable(|| Ok(self.x + self.y))?;
        let x = cs.new_witness_variable(|| Ok(self.x))?;
        let y = cs.new_witness_variable(|| Ok(self.y))?;
        cs.enforce_constraint(lc!() + x, lc!() + y, lc!() + product)?;
        cs.enforce_constraint(lc!() + x + y, lc!() + Variable::One, lc!() + sum)?;
        Ok(())
    }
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

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn vectors() -> String {
    let mut rng = StdRng::seed_from_u64(42);
    let (x, y) = (Fr::from(3u64), Fr::from(5u64));
    let (pk, vk) = Groth16::<Bls12_381>::circuit_specific_setup(MulAdd { x, y }, &mut rng).unwrap();
    let proof = Groth16::<Bls12_381>::prove(&pk, MulAdd { x, y }, &mut rng).unwrap();
    let inputs = [x * y, x + y];
    assert!(Groth16::<Bls12_381>::verify(&vk, &inputs, &proof).unwrap());

    let mut vk_bytes = point(&vk.alpha_g1);
    for g2 in [vk.beta_g2, vk.gamma_g2, vk.delta_g2] {
        vk_bytes.extend(point(&g2));
    }
    for ic in &vk.gamma_abc_g1 {
        vk_bytes.extend(point(ic));
    }
    let proof_bytes = [point(&-proof.a), point(&proof.b), point(&proof.c)].concat();
    let input_bytes: Vec<u8> = inputs.iter().flat_map(|f| f.into_bigint().to_bytes_be()).collect();

    format!(
        "{{\n    \"verifyingKey\": \"{}\",\n    \"proof\": \"{}\",\n    \"publicInputs\": \"{}\"\n}}\n",
        hex(&vk_bytes),
        hex(&proof_bytes),
        hex(&input_bytes)
    )
}

fn check(name: &str, generated: String) {
    let path = format!("{}/../tests/vectors/{name}.json", env!("CARGO_MANIFEST_DIR"));
    if std::env::var_os("UPDATE_VECTORS").is_some() {
        std::fs::write(&path, &generated).unwrap();
    }
    let committed = std::fs::read_to_string(&path).unwrap();
    assert_eq!(committed, generated, "{path} is stale, rerun with UPDATE_VECTORS=1");
}

#[test]
fn vectors_are_current() {
    check("bls12_381", vectors());
}
