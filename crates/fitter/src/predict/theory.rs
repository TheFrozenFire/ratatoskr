//! The fitter's integer quotes against `defi-proofs`.
//!
//! `rocq/curve/ConstantProduct.v` proves the cleared identity
//! `out = (y * k * dx) / (x + k * dx)`. [`product_out`] is that
//! identity after floor division. A fee-free quote uses `k = 1`.
//! A withheld fee floors `dx * kept / denominator` before the
//! division, so it sits at or under the single floor of the
//! cleared formula. `cp_subadditive` is a fact about the rational
//! quote. The floor quote does not inherit it.

use super::{cp_den, cp_num, product_out};
use num_bigint::BigInt;

fn z(value: i64) -> BigInt {
    BigInt::from(value)
}

fn fee_free(reserve_in: i64, reserve_out: i64, amount: i64) -> BigInt {
    product_out(&z(reserve_in), &z(reserve_out), &z(amount), &z(0), &z(1))
        .expect("positive reserves")
}

fn cleared_floor(reserve_in: i64, reserve_out: i64, multiplier: i64, amount: i64) -> BigInt {
    let numer = cp_num(&z(reserve_out), &z(multiplier), &z(amount));
    let denom = cp_den(&z(reserve_in), &z(multiplier), &z(amount));
    &numer / &denom
}

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = ["cp_num", "cp_den"],
    relation = "floor",
)]
#[test]
fn a_fee_free_quote_is_the_floor_of_the_constant_product() {
    for reserve_in in 1..=8 {
        for reserve_out in 1..=8 {
            for amount in 0..=8 {
                assert_eq!(
                    fee_free(reserve_in, reserve_out, amount),
                    cleared_floor(reserve_in, reserve_out, 1, amount)
                );
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = ["cp_zero_input", "cp_monotone", "cp_bounded"],
    relation = "floor",
)]
#[test]
fn a_fee_free_quote_is_monotone_bounded_and_zero_at_zero() {
    for reserve_in in 1..=6 {
        for reserve_out in 1..=6 {
            assert_eq!(fee_free(reserve_in, reserve_out, 0), z(0));
            let mut previous = z(0);
            for amount in 0..=8 {
                let output = fee_free(reserve_in, reserve_out, amount);
                assert!(previous <= output);
                assert!(output < z(reserve_out));
                previous = output;
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = "cp_strict_monotone",
    relation = "floor"
)]
#[test]
fn a_larger_input_need_not_raise_the_floor_quote() {
    assert_eq!(fee_free(1000, 3, 1), z(0));
    assert_eq!(fee_free(1000, 3, 2), z(0));
    let low = cp_num(&z(3), &z(1), &z(1)) * cp_den(&z(1000), &z(1), &z(2));
    let high = cp_num(&z(3), &z(1), &z(2)) * cp_den(&z(1000), &z(1), &z(1));
    assert!(low < high);
}

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = ["fee_num", "fee_den"],
    relation = "floor",
)]
#[test]
fn a_withheld_fee_floors_before_the_constant_product() {
    let reserve_in = z(1000);
    let reserve_out = z(2000);
    let denominator = z(1000);
    let kept = z(997);
    let fee = &denominator - &kept;
    for amount in [0_i64, 1, 999, 1000, 1001, 50_000] {
        let amount = z(amount);
        let stored =
            product_out(&reserve_in, &reserve_out, &amount, &fee, &denominator).expect("quote");
        let numer = &reserve_out * &kept * &amount;
        let denom = &reserve_in * &denominator + &kept * &amount;
        let single = &numer / &denom;
        assert!(stored <= single);
    }
    let divisible = z(1000);
    let stored = product_out(&reserve_in, &reserve_out, &divisible, &fee, &denominator)
        .expect("divisible tender");
    let numer = &reserve_out * &kept * &divisible;
    let denom = &reserve_in * &denominator + &kept * &divisible;
    assert_eq!(stored, &numer / &denom);
}

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = "cp_subadditive",
    relation = "cleared"
)]
#[test]
fn the_cleared_split_stays_under_the_separate_quotes() {
    for reserve_in in 0..=4 {
        for reserve_out in 0..=4 {
            for multiplier in 0..=3 {
                for left in 0..=4 {
                    for right in 0..=4 {
                        let x = z(reserve_in);
                        let y = z(reserve_out);
                        let k = z(multiplier);
                        let sum = z(left + right);
                        let left_den = cp_den(&x, &k, &z(left));
                        let right_den = cp_den(&x, &k, &z(right));
                        let combined = cp_num(&y, &k, &sum) * &left_den * &right_den;
                        let separate = cp_num(&y, &k, &z(left)) * &right_den
                            + cp_num(&y, &k, &z(right)) * &left_den;
                        assert!(combined <= separate * cp_den(&x, &k, &sum));
                    }
                }
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = "cp_subadditive",
    relation = "floor"
)]
#[test]
fn the_floor_quote_can_break_the_split_bound() {
    let together = fee_free(5, 5, 2);
    let split = fee_free(5, 5, 1) + fee_free(5, 5, 1);
    assert_eq!(together, z(1));
    assert_eq!(split, z(0));
    assert!(together > split);
}

#[test]
fn list_defi_proofs_attestations() {
    let mut buf = Vec::new();
    attest::write_attestations(&mut buf).expect("attestations");
    let text = String::from_utf8(buf).expect("utf8");
    attest::emit();
    assert_eq!(
        text,
        "\
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_monotone_bounded_and_zero_at_zero\",\"theory\":\"cp_bounded\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_the_floor_of_the_constant_product\",\"theory\":\"cp_den\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_monotone_bounded_and_zero_at_zero\",\"theory\":\"cp_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_the_floor_of_the_constant_product\",\"theory\":\"cp_num\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_larger_input_need_not_raise_the_floor_quote\",\"theory\":\"cp_strict_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"cleared\",\"test\":\"the_cleared_split_stays_under_the_separate_quotes\",\"theory\":\"cp_subadditive\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"the_floor_quote_can_break_the_split_bound\",\"theory\":\"cp_subadditive\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_monotone_bounded_and_zero_at_zero\",\"theory\":\"cp_zero_input\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_withheld_fee_floors_before_the_constant_product\",\"theory\":\"fee_den\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_withheld_fee_floors_before_the_constant_product\",\"theory\":\"fee_num\"}
"
    );
}
