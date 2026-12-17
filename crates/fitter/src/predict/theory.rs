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
    chord_quote, cp_den, cp_num, hyp_A, hyp_D, hyp_N, hyp_P, hyp_Q, hyperbola_in, hyperbola_out,
    product_out, stable_d, stable_swap_out, weighted_out, WAD,
};
use num_bigint::BigInt;
use num_traits::Signed;
use routing::{segments_from_knots, Action, SlopeSegment};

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

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = [
        "cp_invariant",
        "cp_marginal_decreasing",
        "cp_average_rate_decreasing",
        "cp_midpoint_concave",
    ],
    relation = "floor",
)]
#[test]
fn the_floor_quote_keeps_the_reserve_product_and_can_break_the_cleared_shape() {
    for reserve_in in 1..=5 {
        for reserve_out in 1..=5 {
            for amount in 0..=6 {
                let output = fee_free(reserve_in, reserve_out, amount);
                let denominator = reserve_in + amount;
                assert!(z(denominator) * (z(reserve_out) - &output) >= z(reserve_in * reserve_out));
            }
        }
    }
    let flat = fee_free(5, 5, 1);
    assert_eq!(flat, z(0));
    assert!(z(6) * (z(5) - &flat) > z(25));

    let first = fee_free(5, 5, 3) - fee_free(5, 5, 2);
    let next = fee_free(5, 5, 4) - fee_free(5, 5, 3);
    assert!(first < next);

    assert!(fee_free(5, 5, 1) * z(2) < fee_free(5, 5, 2) * z(1));
    assert!(fee_free(5, 5, 1) + fee_free(5, 5, 3) < fee_free(5, 5, 2) * z(2));
}

#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = ["cp_backward_monotone", "cp_inverse_round_trip"],
    relation = "ceil",
)]
#[attest::defi_proofs(
    path = "rocq/curve/ConstantProduct.v",
    theory = "cp_forward_of_inverse",
    relation = "floor"
)]
#[test]
fn the_ceiling_input_meets_the_target_and_does_not_fall_as_the_target_grows() {
    for reserve_in in 1..=5 {
        for reserve_out in 1..=6 {
            let mut previous = z(0);
            for target in 0..reserve_out {
                let input = simulate::depletion::backward_input(
                    &z(reserve_in),
                    &z(reserve_out),
                    &z(1),
                    &z(target),
                )
                .expect("target inside the reserve");
                assert!(previous <= input);
                previous = input.clone();
                let forward = product_out(&z(reserve_in), &z(reserve_out), &input, &z(0), &z(1))
                    .expect("quote");
                assert!(forward >= z(target));
                if input > z(0) {
                    let short =
                        product_out(&z(reserve_in), &z(reserve_out), &(&input - 1), &z(0), &z(1))
                            .expect("quote");
                    assert!(short < z(target));
                }
            }
            for amount in 0..=6 {
                let output = fee_free(reserve_in, reserve_out, amount);
                let back = simulate::depletion::backward_input(
                    &z(reserve_in),
                    &z(reserve_out),
                    &z(1),
                    &output,
                )
                .expect("output is inside the reserve");
                assert!(back <= z(amount));
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/curve/StableSwap.v",
    theory = ["stable_zero_A_equation", "stable_zero_A_same_product"],
    relation = "cleared",
)]
#[test]
fn a_zero_amplification_pool_keeps_the_constant_product() {
    for (left, right) in [(4_i64, 9), (6, 6), (2, 18), (1, 36), (12, 3)] {
        let total = stable_d(&[z(left), z(right)], &z(0)).expect("square product");
        assert_eq!(z(4) * &total * z(left) * z(right), &total * &total * &total);
    }
    let four_and_nine = stable_d(&[z(4), z(9)], &z(0)).expect("d");
    let six_and_six = stable_d(&[z(6), z(6)], &z(0)).expect("d");
    assert_eq!(four_and_nine, six_and_six);
    assert_eq!(z(4) * z(9), z(6) * z(6));
    assert!(stable_d(&[z(2), z(3)], &z(0)).is_none());
    assert_eq!(
        stable_swap_out(
            &[z(100), z(80)],
            z(0),
            z(0),
            z(1),
            z(25),
            z(0),
            z(1),
            true,
            z(0),
        ),
        product_out(&z(100), &z(80), &z(25), &z(0), &z(1))
    );
}

#[test]
fn a_balanced_stable_quote_stays_next_to_the_constant_product_quote() {
    for reserve in [1_000_i64, 10_000] {
        for amp in [10_i64, 100, 2_000] {
            for amount in [10_i64, 50, 100] {
                let stable = stable_swap_out(
                    &[z(reserve), z(reserve)],
                    z(amp),
                    z(0),
                    z(1),
                    z(amount),
                    z(0),
                    z(1),
                    true,
                    z(0),
                )
                .unwrap_or_else(|| panic!("stable {reserve} {amp} {amount}"));
                let product = fee_free(reserve, reserve, amount);
                assert!(
                    &stable + 1 >= product,
                    "stable {stable} product {product} at {reserve} {amp} {amount}"
                );
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/curve/WeightedPool.v",
    theory = "weight_marginal_falls",
    relation = "floor"
)]
#[test]
fn an_unequal_weight_floor_can_raise_the_next_unit() {
    let reserve = z(1_000);
    let mut previous = z(0);
    let mut previous_step = z(0);
    let mut rose = false;
    for amount in 1..=30 {
        let output =
            weighted_out(&reserve, &reserve, &z(1), &z(4), &z(amount), &z(0)).expect("weight");
        let step = &output - &previous;
        if amount > 1 && step > previous_step {
            rose = true;
        }
        previous_step = step;
        previous = output;
    }
    assert!(rose);
}

#[attest::defi_proofs(
    path = "rocq/fit/Hyperbola.v",
    theory = ["hyp_below_asymptote", "hyp_secants_fall"],
    relation = "floor",
)]
#[attest::defi_proofs(
    path = "rocq/fit/Hyperbola.v",
    theory = ["hyp_monotone", "two_point_positive"],
    relation = "cleared",
)]
#[test]
fn a_hyperbola_stays_under_its_asymptote_and_its_floor_secant_can_rise() {
    let x1 = z(2);
    let y1 = z(4);
    let x2 = z(4);
    let y2 = z(6);
    let scale = hyp_A(&x1, &y1, &x2, &y2);
    let offset = hyp_D(&x1, &y1, &x2, &y2);
    let rise = hyp_N(&x1, &y1, &x2, &y2);
    assert!(scale.is_positive() && offset.is_positive() && rise.is_positive());
    for left in 1..=6 {
        for right in left..=8 {
            let low = &scale * z(left) * (&rise + &offset * z(right));
            let high = &scale * z(right) * (&rise + &offset * z(left));
            assert!(low <= high);
        }
    }
    let mut previous = z(0);
    for amount in 1..=12 {
        let output = hyperbola_out(&x1, &y1, &x2, &y2, &z(amount)).expect("quote");
        assert!(previous <= output);
        assert!(&output * &offset < scale);
        previous = output;
    }
    let at_four = hyperbola_out(&x1, &y1, &x2, &y2, &z(4)).expect("four");
    let at_five = hyperbola_out(&x1, &y1, &x2, &y2, &z(5)).expect("five");
    let at_six = hyperbola_out(&x1, &y1, &x2, &y2, &z(6)).expect("six");
    assert_eq!(&at_five - &at_four, z(0));
    assert!(&at_six - &at_five > z(0));
}

#[attest::defi_proofs(
    path = "rocq/fit/Piecewise.v",
    theory = [
        "span_left_ge_long",
        "span_long_ge_right",
        "three_increasing",
        "origin_extension",
    ],
    relation = "cleared",
)]
#[test]
fn a_lowered_rising_secant_keeps_the_chord_spans_in_order() {
    let action = Action {
        kind: 1,
        pool: [1; 32],
    };
    let rising = [(z(2), z(2)), (z(4), z(6))];
    let repaired: Vec<SlopeSegment> = segments_from_knots(&rising, action);
    assert_eq!(repaired.len(), 2);
    assert!(&repaired[1].output * &repaired[0].width <= &repaired[0].output * &repaired[1].width);
    let quote = chord_quote(&[(z(2), z(4)), (z(6), z(6))]).expect("chord");
    let y0 = quote(z(0)).expect("origin");
    let y1 = quote(z(2)).expect("left");
    let y2 = quote(z(6)).expect("right");
    assert_eq!(y0, z(0));
    assert!(y0 <= y2);
    assert!((&y2 - &y0) * z(2) <= (&y1 - &y0) * z(6));
    assert!((&y2 - &y1) * z(6) <= (&y2 - &y0) * z(4));
    assert!(&y2 * z(2) <= &y1 * z(6));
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
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"the_floor_quote_keeps_the_reserve_product_and_can_break_the_cleared_shape\",\"theory\":\"cp_average_rate_decreasing\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"ceil\",\"test\":\"the_ceiling_input_meets_the_target_and_does_not_fall_as_the_target_grows\",\"theory\":\"cp_backward_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_monotone_bounded_and_zero_at_zero\",\"theory\":\"cp_bounded\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_the_floor_of_the_constant_product\",\"theory\":\"cp_den\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"cleared\",\"test\":\"a_positive_input_reserve_keeps_a_positive_denominator\",\"theory\":\"cp_den_pos\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"the_ceiling_input_meets_the_target_and_does_not_fall_as_the_target_grows\",\"theory\":\"cp_forward_of_inverse\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"the_floor_quote_keeps_the_reserve_product_and_can_break_the_cleared_shape\",\"theory\":\"cp_invariant\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"ceil\",\"test\":\"the_ceiling_input_meets_the_target_and_does_not_fall_as_the_target_grows\",\"theory\":\"cp_inverse_round_trip\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"the_floor_quote_keeps_the_reserve_product_and_can_break_the_cleared_shape\",\"theory\":\"cp_marginal_decreasing\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"the_floor_quote_keeps_the_reserve_product_and_can_break_the_cleared_shape\",\"theory\":\"cp_midpoint_concave\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_monotone_bounded_and_zero_at_zero\",\"theory\":\"cp_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_the_floor_of_the_constant_product\",\"theory\":\"cp_num\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_larger_input_need_not_raise_the_floor_quote\",\"theory\":\"cp_strict_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"the_floor_quote_can_break_the_split_bound\",\"theory\":\"cp_subadditive\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_fee_free_quote_is_monotone_bounded_and_zero_at_zero\",\"theory\":\"cp_zero_input\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_withheld_fee_floors_before_the_constant_product\",\"theory\":\"fee_den\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"a_withheld_fee_floors_before_the_constant_product\",\"theory\":\"fee_num\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/StableSwap.v\",\"relation\":\"floor\",\"test\":\"a_balanced_stable_pool_solves_at_twice_the_reserve\",\"theory\":\"stable_peg\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/StableSwap.v\",\"relation\":\"cleared\",\"test\":\"a_zero_amplification_pool_keeps_the_constant_product\",\"theory\":\"stable_zero_A_equation\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/StableSwap.v\",\"relation\":\"cleared\",\"test\":\"a_zero_amplification_pool_keeps_the_constant_product\",\"theory\":\"stable_zero_A_same_product\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/WeightedPool.v\",\"relation\":\"floor\",\"test\":\"equal_weights_quote_as_constant_product\",\"theory\":\"equal_exponents_collapse\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/WeightedPool.v\",\"relation\":\"floor\",\"test\":\"equal_weights_quote_as_constant_product\",\"theory\":\"unit_weights_are_product\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/curve/WeightedPool.v\",\"relation\":\"floor\",\"test\":\"an_unequal_weight_floor_can_raise_the_next_unit\",\"theory\":\"weight_marginal_falls\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_larger_hyperbola_output_does_not_lower_the_backward_input\",\"theory\":\"hyp_backward_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_hyperbola_stays_under_its_asymptote_and_its_floor_secant_can_rise\",\"theory\":\"hyp_below_asymptote\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"cleared\",\"test\":\"a_hyperbola_stays_under_its_asymptote_and_its_floor_secant_can_rise\",\"theory\":\"hyp_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_hyperbola_stays_under_its_asymptote_and_its_floor_secant_can_rise\",\"theory\":\"hyp_secants_fall\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_larger_hyperbola_input_need_not_raise_the_floor_quote\",\"theory\":\"hyp_strict_mono\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_hyperbola_passes_through_its_samples_and_does_not_fall\",\"theory\":\"hyperbola_output_unique\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"floor\",\"test\":\"a_hyperbola_passes_through_its_samples_and_does_not_fall\",\"theory\":\"two_point_monotone\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Hyperbola.v\",\"relation\":\"cleared\",\"test\":\"a_hyperbola_stays_under_its_asymptote_and_its_floor_secant_can_rise\",\"theory\":\"two_point_positive\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"a_chord_hits_its_knots_and_stays_flat_past_the_last\",\"theory\":\"chord_point_balances\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"a_chord_hits_its_knots_and_stays_flat_past_the_last\",\"theory\":\"flat_above_capacity\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"a_chord_hits_its_knots_and_stays_flat_past_the_last\",\"theory\":\"flat_tail_constant\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"a_chord_hits_its_knots_and_stays_flat_past_the_last\",\"theory\":\"flat_tail_constant_ends\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"cleared\",\"test\":\"a_lowered_rising_secant_keeps_the_chord_spans_in_order\",\"theory\":\"origin_extension\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"cleared\",\"test\":\"a_lowered_rising_secant_keeps_the_chord_spans_in_order\",\"theory\":\"span_left_ge_long\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"cleared\",\"test\":\"a_lowered_rising_secant_keeps_the_chord_spans_in_order\",\"theory\":\"span_long_ge_right\"}
{\"module\":\"fitter::predict::theory\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"cleared\",\"test\":\"a_lowered_rising_secant_keeps_the_chord_spans_in_order\",\"theory\":\"three_increasing\"}
"

    );
}
