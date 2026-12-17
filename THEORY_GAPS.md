# Theory gaps

Working inventory for `test/theory-properties`. A line here is a `defi-proofs` theorem the ratatoskr crates do not exercise. An attestation calls a crate function and checks what that function returns. It does not restate the cleared polynomial in the test.

`relation = "floor"` means the stored quote is the integer floor of the proved statement. `relation = "cleared"` means the crate function is the integer statement itself. `relation = "ceil"` means the crate function is the integer ceiling. `simulate::depletion::backward_input` is a ceiling of `input * target / (kept * (output - target))`. Its records use `ceil`.

`stable_dominates_cp_open_named` in `rocq/curve/StableSwap.v` is stated and unproved. It is not a missing implementation check. A balanced-pool comparison of `stable_swap_out` and `product_out` is not an attestation of that statement.

`cargo run -p attest --bin theory-catalog` prints one catalog from the fitter, routing, simulate, and optimizer test binaries and checks it against this file.

## Crates with no quote, basket, or ledger function

`action`, `chain`, `config`, `discover`, `era`, `eth-p2p`, `filter`, `journal`, `observability`, `oracle`, `peer`, `pipeline`, `spot`, `store`, `store-model`, `survey`, and `trade` do not implement these theorems. `searcher` enumerates paths. It does not score them by the ranking cross product or by `best_quote`. `venue::fit::domain::bisect_local` walks a pool quote until the quote is exhausted. That is not the basket cost in `rocq/search/Bisect.v`.

## `rocq/curve/ConstantProduct.v`

Exercised: `cp_average_rate_decreasing`, `cp_backward_monotone`, `cp_bounded`, `cp_den`, `cp_den_pos`, `cp_forward_of_inverse`, `cp_invariant`, `cp_inverse_round_trip`, `cp_marginal_decreasing`, `cp_midpoint_concave`, `cp_monotone`, `cp_num`, `cp_strict_monotone`, `cp_subadditive`, `cp_zero_input`, `depletion_combined`, `depletion_input_reserve`, `depletion_output_reserve`, `fee_den`, `fee_den_drops_input`, `fee_den_pos`, `fee_num`, `fee_product_growth`, `fee_residual_output`, `fee_round_trip_exact`, `fee_round_trip_shortfall`, `fee_shortfall_factors`, `retained_order_denominators_differ`, `retained_split_gap_pos`, `retained_split_no_gap_on_zero_piece`, `retained_split_no_gap_without_fee`, `retained_split_pays_less`.

Not exercised:

- `cp_spot_upper`, `cp_gap_exact`, `cp_gap_quadratic`. No quote function returns the spot or the gap.

The cleared form of the subadditive split is not attested. The floor quote does not satisfy it, and no crate function returns the cleared comparison.

## `rocq/curve/StableSwap.v`

Exercised: `stable_peg`, `stable_zero_A_equation`, `stable_zero_A_same_product`.

Not exercised:

- `product_output_is_constant_product`. The identity is the fee-free product. `product_out` is its floor.

## `rocq/curve/WeightedPool.v`

Exercised: `equal_exponents_collapse`, `unit_weights_are_product`, `weight_marginal_falls`.

Not exercised:

- `preserving_output_unique`, `preserving_output_shrinks`. Unequal weights use an 80-digit floor power. That approximation is not the invariant-preserving trade. The marginal record is the floor quote, which can raise the next unit.

## `rocq/curve/CubicStable.v`

Exercised: none.

Not exercised:

- `cubic_inv_factored`, `cubic_inv_increasing_a`, `cubic_preserving_shrinks`. `fitter::predict::spline::cubic_quote` is a Hermite spline. It is not `cubic_inv`.

## `rocq/curve/MultiTick.v`

Exercised: none.

Not exercised:

- `kink_second_tick_under_tangent`, `kink_bound_fails_when_slope_rises`. Comparing a second tick with the ending tangent rebuilds the virtual reserves. `concentrated_out` does not return that tangent.

## `rocq/curve/Concentrated.v`

Exercised: none.

Not exercised:

- `tick_is_constant_product`, `tick_subadditive`, `scaled_reserves_upper`, `scaled_reserves_lower`. `concentrated_out` walks initialized ticks. The only comparison with one tick's constant-product quote rebuilds that tick's virtual reserves.

## `rocq/fit/Hyperbola.v`

Exercised: `hyp_backward_monotone`, `hyp_below_asymptote`, `hyp_monotone`, `hyp_secants_fall`, `hyp_strict_mono`, `hyperbola_output_unique`, `two_point_monotone`, `two_point_positive`.

Not exercised:

- `hyp_secant_identity`, `hyp_secant_ge_right_derivative`, `hyp_left_derivative_ge_secant`, `hyperbola_third_point`, `hyperbola_off_curve`, `hyp_backward`. `hyp_backward` is the identity `x * (A - y) = y * B`. `hyperbola_in` is the floor of the two-point backward map, not that identity.

## `rocq/fit/Join.v`

Exercised: none.

Not exercised:

- `linear_kink_cross`, `hyp_values_meet`, `hyp_join_slopes`, `hyp_join_concave`. No function joins two concave pieces and returns the cross secant.

## `rocq/fit/Minorant.v`

Exercised: none.

Not exercised:

- `terminal_under_knot`, `minorant_terminal_le_sample`, `slope_iff_under_extension`, `sample_slopes_rise`, `ray_is_concave`, `greedy_is_concave`, `ray_under_samples`, `greedy_under_samples`, `ray_and_greedy_incomparable`, `efficiency_prefix_caps_terminal`, `no_pointwise_greatest_minorant`, `binding_average_is_seven`, `ray_meets_capacity`, `greedy_below_capacity`, `ray_piece_concave`. No minorant, ray, or prefix-efficiency function exists.

## `rocq/fit/Merge.v`

Exercised: `cap_increment_bounded`, `greedy_dominates_split`, `greedy_knots_concave`.

Not exercised:

- `separate_curves_are_concave`, `pointwise_max_values`, `pointwise_max_kinks_up`. Those are about the pointwise maximum. `merge` takes the steeper slope first. It does not return the pointwise maximum.

## `rocq/fit/Piecewise.v`

Exercised: `chord_point_balances`, `flat_above_capacity`, `flat_tail_constant`, `flat_tail_constant_ends`, `inverse_on_piece`, `inverse_unique_on_piece`, `origin_extension`, `span_left_ge_long`, `span_long_ge_right`, `three_increasing`.

Not exercised:

- `concave_above_chord`, `interpolant_under_concave`, `swap_slopes_rise`, `flat_tail_slope`, `flat_tail_capacity`. `chord_quote` is the chord. The concavity theorems compare that chord with a concave function the crate does not take as an argument. `segments_from_knots` lowers a rising secant. That is not `swap_slopes_rise`.

## `rocq/route/Basket.v`

Exercised: `basket_count_monotone`, `binding_leg`, `count_is_min`, `div_negative_iff_holding`, `fixed_cost_comparison`, `last_count_is_div`, `last_count_monotone`, `negative_count_means_negative_holding`, `negative_holding_supports_no_nonnegative`, `nonnegative_count_needs_holding`, `past_last_fails`, `slack_leg`, `support_monotone`, `uneven_split_lowers_the_count`, `zero_count_supported`.

## `rocq/route/Hub.v`

Exercised: `added_label_cannot_lower`, `direction_quotes_differ`, `hub_index_misses_outside_bridge`, `hub_order_differs`, `hub_winner_depends_on_size`, `label_choice_admits_both`, `label_choice_is_one_candidate`, `label_choice_order`, `larger_cross_wins`, `two_hub_den_pos`, `two_hub_monotone`, `two_hub_strict_monotone`, `two_hub_zero`.

## `rocq/route/Impact.v`

Exercised: none.

Not exercised:

- `impact_ceiling_iff`, `impact_ceiling_input`, `impact_ceiling_output`, `impact_output_under_ceiling`. `simulate::impact` is `1 - retained` on a priced route. It is not the constant-product ceiling `k * dx / (x + k * dx)`.

## `rocq/route/Ledger.v`

Exercised: `separate_quotes_exceed_net`, `three_coin_orders_differ`, `trading_input_step`, `trading_set_combines`, `trading_set_either_order`, `trading_set_on_level`, `trading_set_round_trip`, `trading_set_round_trip_den_pos`, `trading_set_round_trip_exact`, `trading_set_round_trip_pos`, `trading_set_sum_commutes`.

## `rocq/route/Leontief.v`

Exercised: `le_every_cap`, `leontief_above_balance`, `leontief_below_balance`, `past_the_min_breaks_a_cap`.

Not exercised:

- `need_downward_closed`, `leontief_leg_monotone`, `nleg_balance_maximizes`. No function takes an arbitrary monotone need, and no function maximizes a multi-leg objective past the two-leg balance the basket count already uses.

## `rocq/route/MultiHop.v`

Exercised: `hop_den_pos`, `hop_monotone`, `hop_strict_monotone`, `hop_zero_input`, `two_hop_subadditive`.

Not exercised:

- `compose_subadditive`. The theorem quantifies over an arbitrary monotone subadditive outer quote. No crate function takes two such quotes and composes them.

## `rocq/route/Routing.v`

Exercised: `braess_cross`, `braess_cross_raises_the_latency`, `braess_split`, `linear_social_gap`, `pigou_constant_corner_loses`, `pigou_cost_at_least_three`, `pigou_cost_gap`, `pigou_cost_poly`, `pigou_costs`, `pigou_equilibrium_marginals_differ`, `pigou_linear_corner_ties`, `pigou_optimum_equalizes_marginals`, `pigou_ratio`, `pigou_split_latencies_differ`, `pigou_unique_minimum`.

## `rocq/route/Split.v`

Exercised: `cp_split_ratio_monotone`, `cp_split_ratio_strict`.

## `rocq/search/Bisect.v`

Exercised: `basket_backward_monotone`, `bisection_shrinks_the_bracket`, `bisection_terminal`, `joint_threshold_is_min`, `threshold_exists`, `threshold_unique`.

## `rocq/search/Conduit.v`

Exercised: none.

Not exercised:

- `best_quote_dominates`, `corner_split_is_first_leg`, `parallel_copies_dominate`, `parallel_split_beats_corner`. No function picks the maximum of a list of constant-product quotes. The parallel-copy statement is the subadditive split. The floor quote does not inherit it.

## `rocq/search/Ranking.v`

Exercised: `capacity_efficiency_diverge`, `dropping_a_better_candidate_loses`, `multileg_beats_direct`.

Not exercised:

- `candidate_order_irrelevant`. `label_choice` is the three-key maximum already attested in `rocq/route/Hub.v`. Nothing in the searcher ignores the order of two ranked quotes.
