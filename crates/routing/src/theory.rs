//! Routing against `defi-proofs`.
//!
//! `rocq/fit/Merge.v` `greedy_dominates_split` is the slope merge:
//! with the steeper integer slope consumed first, every other split
//! of the same input pays at most [`merge`]. `rocq/route/MultiHop.v`
//! `hop_monotone` and `hop_zero_input` are the cleared two-leg quote
//! in [`crate::hub`].

use crate::hub::{hop_den, hop_num, larger_cross_wins, product_den, product_num, Leg};
use crate::{merge, quote, Action, SlopeSegment};
use num_bigint::BigInt;

fn z(value: i64) -> BigInt {
    BigInt::from(value)
}

fn action(byte: u8) -> Action {
    let mut pool = [0_u8; 32];
    pool[31] = byte;
    Action { kind: 1, pool }
}

fn slope(slope: i64, width: i64, pool: u8) -> SlopeSegment {
    SlopeSegment {
        width: z(width),
        output: z(slope) * z(width),
        action: action(pool),
    }
}

fn leg(input: i64, output: i64, multiplier: i64) -> Leg {
    Leg {
        input: z(input),
        output: z(output),
        multiplier: z(multiplier),
    }
}

#[attest::defi_proofs(
    path = "rocq/fit/Merge.v",
    theory = "greedy_dominates_split",
    relation = "cleared"
)]
#[test]
fn the_steeper_slope_dominates_every_split() {
    for steep in 0..=4 {
        for shallow in 0..=steep {
            for steep_width in 0..=4 {
                for shallow_width in 0..=4 {
                    let members = [
                        vec![slope(steep, steep_width, 1)],
                        vec![slope(shallow, shallow_width, 2)],
                    ];
                    let merged = merge(&members);
                    for input in 0..=(steep_width + shallow_width) {
                        let best = quote(&merged, &z(input));
                        for left in 0..=input {
                            let right = input - left;
                            let pay = quote(&[slope(steep, steep_width, 1)], &z(left))
                                + quote(&[slope(shallow, shallow_width, 2)], &z(right));
                            assert!(pay <= best, "{left}+{right} pays {pay} above {best}");
                        }
                    }
                }
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/route/MultiHop.v",
    theory = ["hop_zero_input", "hop_den_pos", "hop_monotone", "hop_strict_monotone"],
    relation = "cleared",
)]
#[test]
fn a_two_leg_quote_does_not_fall_and_zero_input_quotes_zero() {
    for x1 in 0..=2 {
        for y1 in 0..=2 {
            for k1 in 0..=2 {
                for x2 in 0..=2 {
                    for y2 in 0..=2 {
                        for k2 in 0..=2 {
                            let first = leg(x1, y1, k1);
                            let second = leg(x2, y2, k2);
                            assert_eq!(hop_num(&first, &second, &z(0)), z(0));
                            let mut previous_num = hop_num(&first, &second, &z(0));
                            let mut previous_den = hop_den(&first, &second, &z(0));
                            for amount in 1..=3 {
                                let numer = hop_num(&first, &second, &z(amount));
                                let denom = hop_den(&first, &second, &z(amount));
                                assert!(previous_num.clone() * &denom <= &numer * &previous_den);
                                if x1 > 0 && y1 > 0 && k1 > 0 && x2 > 0 && y2 > 0 && k2 > 0 {
                                    assert!(previous_num.clone() * &denom < &numer * &previous_den);
                                }
                                if x1 > 0 && x2 > 0 {
                                    assert!(denom > z(0));
                                }
                                previous_num = numer;
                                previous_den = denom;
                            }
                        }
                    }
                }
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/route/MultiHop.v",
    theory = "two_hop_subadditive",
    relation = "cleared"
)]
#[test]
fn two_cleared_hops_pay_at_least_the_separate_inputs() {
    for x1 in 0..=2 {
        for y1 in 0..=2 {
            for k1 in 0..=2 {
                for x2 in 0..=2 {
                    for y2 in 0..=2 {
                        for k2 in 0..=2 {
                            let first = leg(x1, y1, k1);
                            let second = leg(x2, y2, k2);
                            for left in 0..=2 {
                                for right in 0..=2 {
                                    let together = hop_num(&first, &second, &z(left + right))
                                        * hop_den(&first, &second, &z(left))
                                        * hop_den(&first, &second, &z(right));
                                    let split = (hop_num(&first, &second, &z(left))
                                        * hop_den(&first, &second, &z(right))
                                        + hop_num(&first, &second, &z(right))
                                            * hop_den(&first, &second, &z(left)))
                                        * hop_den(&first, &second, &z(left + right));
                                    assert!(together <= split);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/fit/Merge.v",
    theory = "cap_increment_bounded",
    relation = "cleared"
)]
#[test]
fn growing_one_slope_raises_its_quote_by_at_most_the_slope() {
    for slope_value in 0..=4 {
        for width in 1..=4 {
            let curve = [slope(slope_value, width, 1)];
            for start in 0..=6 {
                for extra in 0..=3 {
                    let before = quote(&curve, &z(start));
                    let after = quote(&curve, &z(start + extra));
                    assert!(after - before <= z(slope_value) * z(extra));
                }
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/fit/Merge.v",
    theory = "greedy_knots_concave",
    relation = "cleared"
)]
#[test]
fn a_merged_curve_does_not_steepen() {
    for steep in 0..=4 {
        for shallow in 0..=steep {
            for steep_width in 1..=4 {
                for shallow_width in 1..=4 {
                    let merged = merge(&[
                        vec![slope(steep, steep_width, 1)],
                        vec![slope(shallow, shallow_width, 2)],
                    ]);
                    let mut previous = quote(&merged, &z(0));
                    let mut earlier_step: Option<BigInt> = None;
                    for input in 1..=(steep_width + shallow_width) {
                        let paid = quote(&merged, &z(input));
                        let step = &paid - &previous;
                        if let Some(earlier) = &earlier_step {
                            assert!(step <= *earlier);
                        }
                        earlier_step = Some(step);
                        previous = paid;
                    }
                }
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/search/Ranking.v",
    theory = ["capacity_efficiency_diverge", "multileg_beats_direct"],
    relation = "cleared",
)]
#[test]
fn a_small_trade_and_a_two_hop_path_can_beat_the_deeper_direct_pool() {
    let generous_num = product_num(&z(20), &z(1), &z(10));
    let generous_den = product_den(&z(10), &z(1), &z(10));
    let deep_num = product_num(&z(100), &z(1), &z(10));
    let deep_den = product_den(&z(1000), &z(1), &z(10));
    assert!(z(20) < z(100));
    assert!(larger_cross_wins(
        &generous_num,
        &generous_den,
        &deep_num,
        &deep_den
    ));
    let large_generous = product_num(&z(20), &z(1), &z(1000));
    let large_generous_den = product_den(&z(10), &z(1), &z(1000));
    let large_deep = product_num(&z(100), &z(1), &z(1000));
    let large_deep_den = product_den(&z(1000), &z(1), &z(1000));
    assert!(larger_cross_wins(
        &large_deep,
        &large_deep_den,
        &large_generous,
        &large_generous_den
    ));
    let direct_num = product_num(&z(10), &z(1), &z(10));
    let direct_den = product_den(&z(100), &z(1), &z(10));
    let via_num = hop_num(&leg(10, 10, 1), &leg(10, 50, 1), &z(10));
    let via_den = hop_den(&leg(10, 10, 1), &leg(10, 50, 1), &z(10));
    assert!(larger_cross_wins(
        &via_num,
        &via_den,
        &direct_num,
        &direct_den
    ));
}

#[attest::defi_proofs(
    path = "rocq/route/Split.v",
    theory = ["cp_split_ratio_monotone", "cp_split_ratio_strict"],
    relation = "cleared",
)]
#[test]
fn moving_the_budget_toward_one_leg_raises_that_leg_against_the_other() {
    let budget = 8_i64;
    for s in 0..=budget {
        for t in s..=budget {
            let left = product_num(&z(4), &z(1), &z(s))
                * product_den(&z(5), &z(1), &z(t))
                * product_num(&z(6), &z(1), &z(budget - t))
                * product_den(&z(7), &z(1), &z(budget - s));
            let right = product_num(&z(4), &z(1), &z(t))
                * product_den(&z(5), &z(1), &z(s))
                * product_num(&z(6), &z(1), &z(budget - s))
                * product_den(&z(7), &z(1), &z(budget - t));
            assert!(left <= right);
            if s < t {
                assert!(left < right);
            }
        }
    }
}

#[attest::defi_proofs(
    path = "rocq/route/Leontief.v",
    theory = ["leontief_below_balance", "leontief_above_balance"],
    relation = "cleared",
)]
#[test]
fn a_mint_that_fits_the_short_leg_still_fits_the_balance_split() {
    let reserve = z(10);
    let multiplier = z(1);
    let small = z(2);
    let balance = z(5);
    let budget = z(10);
    let above = z(7);
    let small_num = product_num(&reserve, &multiplier, &small);
    let small_den = product_den(&reserve, &multiplier, &small);
    let balance_num = product_num(&reserve, &multiplier, &balance);
    let balance_den = product_den(&reserve, &multiplier, &balance);
    let mint = crate::basket::last_count(&small_num, &small_den).expect("count");
    assert!(crate::basket::supported(&small_num, &small_den, &mint));
    assert!(crate::basket::supported(&balance_num, &balance_den, &mint));

    let other_at_balance = product_num(&reserve, &multiplier, &(&budget - &balance));
    let other_den_at_balance = product_den(&reserve, &multiplier, &(&budget - &balance));
    assert_eq!(
        &balance_num * &other_den_at_balance,
        &other_at_balance * &balance_den
    );
    let short_of_other = &budget - &above;
    let other_num = product_num(&reserve, &multiplier, &short_of_other);
    let other_den = product_den(&reserve, &multiplier, &short_of_other);
    let above_mint = crate::basket::last_count(&other_num, &other_den).expect("count");
    assert!(crate::basket::supported(
        &other_num,
        &other_den,
        &above_mint
    ));
    assert!(crate::basket::supported(
        &balance_num,
        &balance_den,
        &above_mint
    ));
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
{\"module\":\"routing::theory\",\"path\":\"rocq/fit/Merge.v\",\"relation\":\"cleared\",\"test\":\"growing_one_slope_raises_its_quote_by_at_most_the_slope\",\"theory\":\"cap_increment_bounded\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/fit/Merge.v\",\"relation\":\"cleared\",\"test\":\"the_steeper_slope_dominates_every_split\",\"theory\":\"greedy_dominates_split\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/fit/Merge.v\",\"relation\":\"cleared\",\"test\":\"a_merged_curve_does_not_steepen\",\"theory\":\"greedy_knots_concave\"}
{\"module\":\"routing::tests\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"backward_is_the_least_input_that_meets_the_target\",\"theory\":\"flat_above_capacity\"}
{\"module\":\"routing::tests\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"backward_is_the_least_input_that_meets_the_target\",\"theory\":\"inverse_on_piece\"}
{\"module\":\"routing::tests\",\"path\":\"rocq/fit/Piecewise.v\",\"relation\":\"floor\",\"test\":\"backward_is_the_least_input_that_meets_the_target\",\"theory\":\"inverse_unique_on_piece\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"raising_a_holding_does_not_lower_the_count\",\"theory\":\"basket_count_monotone\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"a_count_below_the_last_holds_strictly_and_the_shorter_leg_binds\",\"theory\":\"binding_leg\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"two_outputs_support_the_minimum_of_their_last_counts\",\"theory\":\"count_is_min\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"floor\",\"test\":\"the_last_count_is_the_floor_quotient\",\"theory\":\"div_negative_iff_holding\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"the_open_count_wins_only_when_it_stays_larger_after_its_cost\",\"theory\":\"fixed_cost_comparison\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"floor\",\"test\":\"the_last_count_is_the_floor_quotient\",\"theory\":\"last_count_is_div\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"raising_a_holding_does_not_lower_the_count\",\"theory\":\"last_count_monotone\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"floor\",\"test\":\"the_last_count_is_the_floor_quotient\",\"theory\":\"negative_count_means_negative_holding\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"a_negative_holding_supports_no_nonnegative_count\",\"theory\":\"negative_holding_supports_no_nonnegative\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"a_supported_nonnegative_count_has_a_nonnegative_holding\",\"theory\":\"nonnegative_count_needs_holding\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"a_count_past_the_last_fails_and_a_slack_leg_still_has_room\",\"theory\":\"past_last_fails\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"a_count_below_the_last_holds_strictly_and_the_shorter_leg_binds\",\"theory\":\"slack_leg\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"raising_a_holding_does_not_lower_the_count\",\"theory\":\"support_monotone\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"an_even_split_of_two_identical_legs_supports_a_higher_count\",\"theory\":\"uneven_split_lowers_the_count\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Basket.v\",\"relation\":\"cleared\",\"test\":\"a_negative_holding_supports_no_nonnegative_count\",\"theory\":\"zero_count_supported\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"label_choice_is_one_key_and_ignores_order\",\"theory\":\"added_label_cannot_lower\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"direction_quotes_differ\",\"theory\":\"direction_quotes_differ\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"hub_index_misses_an_outside_bridge\",\"theory\":\"hub_index_misses_outside_bridge\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"hub_order_differs\",\"theory\":\"hub_order_differs\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"hub_winner_depends_on_size\",\"theory\":\"hub_winner_depends_on_size\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"label_choice_is_one_key_and_ignores_order\",\"theory\":\"label_choice_admits_both\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"label_choice_is_one_key_and_ignores_order\",\"theory\":\"label_choice_is_one_candidate\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"label_choice_is_one_key_and_ignores_order\",\"theory\":\"label_choice_order\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"direction_quotes_differ\",\"theory\":\"larger_cross_wins\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"two_hub_denominator_stays_positive\",\"theory\":\"two_hub_den_pos\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"two_hub_increase_factors\",\"theory\":\"two_hub_monotone\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"two_hub_increase_factors\",\"theory\":\"two_hub_strict_monotone\"}
{\"module\":\"routing::hub::tests\",\"path\":\"rocq/route/Hub.v\",\"relation\":\"cleared\",\"test\":\"two_hub_zero_input_quotes_zero\",\"theory\":\"two_hub_zero\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Leontief.v\",\"relation\":\"cleared\",\"test\":\"the_basket_count_fits_every_leg_and_the_next_count_breaks_one\",\"theory\":\"le_every_cap\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/Leontief.v\",\"relation\":\"cleared\",\"test\":\"a_mint_that_fits_the_short_leg_still_fits_the_balance_split\",\"theory\":\"leontief_above_balance\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/Leontief.v\",\"relation\":\"cleared\",\"test\":\"a_mint_that_fits_the_short_leg_still_fits_the_balance_split\",\"theory\":\"leontief_below_balance\"}
{\"module\":\"routing::basket::tests\",\"path\":\"rocq/route/Leontief.v\",\"relation\":\"cleared\",\"test\":\"the_basket_count_fits_every_leg_and_the_next_count_breaks_one\",\"theory\":\"past_the_min_breaks_a_cap\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/MultiHop.v\",\"relation\":\"cleared\",\"test\":\"a_two_leg_quote_does_not_fall_and_zero_input_quotes_zero\",\"theory\":\"hop_den_pos\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/MultiHop.v\",\"relation\":\"cleared\",\"test\":\"a_two_leg_quote_does_not_fall_and_zero_input_quotes_zero\",\"theory\":\"hop_monotone\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/MultiHop.v\",\"relation\":\"cleared\",\"test\":\"a_two_leg_quote_does_not_fall_and_zero_input_quotes_zero\",\"theory\":\"hop_strict_monotone\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/MultiHop.v\",\"relation\":\"cleared\",\"test\":\"a_two_leg_quote_does_not_fall_and_zero_input_quotes_zero\",\"theory\":\"hop_zero_input\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/MultiHop.v\",\"relation\":\"cleared\",\"test\":\"two_cleared_hops_pay_at_least_the_separate_inputs\",\"theory\":\"two_hop_subadditive\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"a_zero_latency_cross_link_raises_the_even_split\",\"theory\":\"braess_cross\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"a_zero_latency_cross_link_raises_the_even_split\",\"theory\":\"braess_cross_raises_the_latency\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"a_zero_latency_cross_link_raises_the_even_split\",\"theory\":\"braess_split\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"linear_social_gap\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_constant_corner_loses\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_cost_at_least_three\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_cost_gap\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_cost_poly\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_costs\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_equilibrium_marginals_differ\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_linear_corner_ties\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_optimum_equalizes_marginals\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_ratio\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_split_latencies_differ\"}
{\"module\":\"routing::latency::tests\",\"path\":\"rocq/route/Routing.v\",\"relation\":\"cleared\",\"test\":\"the_minimum_equalizes_marginals_and_the_corners_cost_more\",\"theory\":\"pigou_unique_minimum\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/Split.v\",\"relation\":\"cleared\",\"test\":\"moving_the_budget_toward_one_leg_raises_that_leg_against_the_other\",\"theory\":\"cp_split_ratio_monotone\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/Split.v\",\"relation\":\"cleared\",\"test\":\"moving_the_budget_toward_one_leg_raises_that_leg_against_the_other\",\"theory\":\"cp_split_ratio_strict\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/search/Ranking.v\",\"relation\":\"cleared\",\"test\":\"a_small_trade_and_a_two_hop_path_can_beat_the_deeper_direct_pool\",\"theory\":\"capacity_efficiency_diverge\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/search/Ranking.v\",\"relation\":\"cleared\",\"test\":\"a_small_trade_and_a_two_hop_path_can_beat_the_deeper_direct_pool\",\"theory\":\"multileg_beats_direct\"}
"

    );
}
