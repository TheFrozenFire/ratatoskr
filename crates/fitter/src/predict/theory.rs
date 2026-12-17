//! The fitter's integer quotes against `defi-proofs`.
//!
//! `rocq/curve/ConstantProduct.v` proves the cleared identity
//! `out = (y * k * dx) / (x + k * dx)`. [`product_out`] is that
//! identity after floor division. A fee-free quote uses `k = 1`.
//! A withheld fee floors `dx * kept / denominator` before the
//! division, so it sits at or under the single floor of the
//! cleared formula. `cp_subadditive` is a fact about the rational
//! quote. The floor quote does not inherit it.

use super::{
    chord_quote, cp_den, cp_num, hyp_P, hyp_Q, hyperbola_in, hyperbola_out, product_out, stable_d,
    weighted_out, WAD,
};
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

#[attest::defi_proofs(
    path = "rocq/fit/Hyperbola.v",
    theory = ["hyperbola_output_unique", "two_point_monotone"],
    relation = "floor",
)]
#[test]
fn a_hyperbola_passes_through_its_samples_and_does_not_fall() {
    let x1 = z(2);
    let y1 = z(4);
    let x2 = z(4);
    let y2 = z(6);
    assert_eq!(hyperbola_out(&x1, &y1, &x2, &y2, &x1), Some(y1.clone()));
    assert_eq!(hyperbola_out(&x1, &y1, &x2, &y2, &x2), Some(y2.clone()));
    let mut previous = z(0);
    for amount in 1..=8 {
        let output = hyperbola_out(&x1, &y1, &x2, &y2, &z(amount)).expect("quote");
        assert!(previous <= output);
        previous = output;
    }
}

#[attest::defi_proofs(
    path = "rocq/curve/WeightedPool.v",
    theory = ["equal_exponents_collapse", "unit_weights_are_product"],
    relation = "floor",
)]
#[test]
fn equal_weights_quote_as_constant_product() {
    let reserve_in = z(1_000);
    let reserve_out = z(2_000);
    let amount = z(25);
    let fee = z(0);
    let product = product_out(&reserve_in, &reserve_out, &amount, &fee, &WAD);
    assert_eq!(
        weighted_out(&reserve_in, &reserve_out, &z(2), &z(2), &amount, &fee),
        product
    );
    assert_eq!(
        weighted_out(&reserve_in, &reserve_out, &z(1), &z(1), &amount, &fee),
        product_out(&reserve_in, &reserve_out, &amount, &fee, &WAD)
    );
}

#[attest::defi_proofs(
    path = "rocq/fit/Piecewise.v",
    theory = [
        "chord_point_balances",
        "flat_tail_constant",
        "flat_tail_constant_ends",
        "flat_above_capacity",
    ],
    relation = "floor",
)]
#[test]
fn a_chord_hits_its_knots_and_stays_flat_past_the_last() {
    let quote = chord_quote(&[(z(0), z(0)), (z(4), z(10)), (z(8), z(16))]).expect("chord");
    assert_eq!(quote(z(4)), Some(z(10)));
    assert_eq!(quote(z(8)), Some(z(16)));
    assert_eq!(quote(z(8)), quote(z(12)));
}

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = "cp_den_pos",
    relation = "cleared"
)]
#[test]
fn a_positive_input_reserve_keeps_a_positive_denominator() {
    for reserve in 1..=6 {
        for multiplier in 0..=4 {
            for amount in 0..=6 {
                assert!(cp_den(&z(reserve), &z(multiplier), &z(amount)) > z(0));
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/fit/Hyperbola.v",
    theory = "hyp_strict_mono",
    relation = "floor"
)]
#[test]
fn a_larger_hyperbola_input_need_not_raise_the_floor_quote() {
    let x1 = z(2);
    let y1 = z(4);
    let x2 = z(4);
    let y2 = z(6);
    assert_eq!(hyperbola_out(&x1, &y1, &x2, &y2, &z(4)), Some(z(6)));
    assert_eq!(hyperbola_out(&x1, &y1, &x2, &y2, &z(5)), Some(z(6)));
    let low = hyp_P(&x1, &y1, &x2, &y2, &z(4)) * hyp_Q(&x1, &y1, &x2, &y2, &z(5));
    let high = hyp_P(&x1, &y1, &x2, &y2, &z(5)) * hyp_Q(&x1, &y1, &x2, &y2, &z(4));
    assert!(low < high);
}

#[attest::defi_proofs(
    path = "rocq/fit/Hyperbola.v",
    theory = "hyp_backward_monotone",
    relation = "floor"
)]
#[test]
fn a_larger_hyperbola_output_does_not_lower_the_backward_input() {
    let x1 = z(2);
    let y1 = z(4);
    let x2 = z(4);
    let y2 = z(6);
    let mut previous = z(0);
    for output in 0..=6 {
        let input = hyperbola_in(&x1, &y1, &x2, &y2, &z(output)).expect("backward");
        assert!(previous <= input);
        previous = input;
    }
}

#[attest::defi_proofs(
    path = "rocq/curve/StableSwap.v",
    theory = "stable_peg",
    relation = "floor"
)]
#[test]
fn a_balanced_stable_pool_solves_at_twice_the_reserve() {
    for amp in [1_i64, 10, 100, 2_000] {
        for reserve in [1_i64, 5, 100, 10_000] {
            let total = stable_d(&[z(reserve), z(reserve)], &z(amp)).expect("invariant");
            assert_eq!(total, z(2 * reserve));
        }
    }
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
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"cleared\",\"test\":\"a_positive_input_reserve_keeps_a_positive_denominator\",\"theory\":\"cp_den_pos\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_monotone_bounded_and_zero_at_zero\",\"theory\":\"cp_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_the_floor_of_the_constant_product\",\"theory\":\"cp_num\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_larger_input_need_not_raise_the_floor_quote\",\"theory\":\"cp_strict_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"the_floor_quote_can_break_the_split_bound\",\"theory\":\"cp_subadditive\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_monotone_bounded_and_zero_at_zero\",\"theory\":\"cp_zero_input\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_withheld_fee_floors_before_the_constant_product\",\"theory\":\"fee_den\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_withheld_fee_floors_before_the_constant_product\",\"theory\":\"fee_num\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/StableSwap.v\",\"relation\":\"floor\",\"test\":\"a_balanced_stable_pool_solves_at_twice_the_reserve\",\"theory\":\"stable_peg\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/WeightedPool.v\",\"relation\":\"floor\",\"test\":\"equal_weights_quote_as_constant_product\",\"theory\":\"equal_exponents_collapse\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/WeightedPool.v\",\"relation\":\"floor\",\"test\":\"equal_weights_quote_as_constant_product\",\"theory\":\"unit_weights_are_product\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_larger_hyperbola_output_does_not_lower_the_backward_input\",\"theory\":\"hyp_backward_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_larger_hyperbola_input_need_not_raise_the_floor_quote\",\"theory\":\"hyp_strict_mono\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_hyperbola_passes_through_its_samples_and_does_not_fall\",\"theory\":\"hyperbola_output_unique\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_hyperbola_passes_through_its_samples_and_does_not_fall\",\"theory\":\"two_point_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"a_chord_hits_its_knots_and_stays_flat_past_the_last\",\"theory\":\"chord_point_balances\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"a_chord_hits_its_knots_and_stays_flat_past_the_last\",\"theory\":\"flat_above_capacity\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"a_chord_hits_its_knots_and_stays_flat_past_the_last\",\"theory\":\"flat_tail_constant\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"a_chord_hits_its_knots_and_stays_flat_past_the_last\",\"theory\":\"flat_tail_constant_ends\"}
"
    );
}
