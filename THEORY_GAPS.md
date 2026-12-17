# Theory gaps

Working inventory for `test/theory-properties`. A line here is a `defi-proofs` theorem the ratatoskr crates do not exercise. An attestation calls a crate function and checks what that function returns. It does not restate the cleared polynomial in the test.

`relation = "floor"` means the stored quote is the integer floor of the proved statement. `relation = "cleared"` means the crate function is the integer statement itself. `simulate::depletion::backward_input` is a ceiling of `input * target / (kept * (output - target))`. The depletion records use `cleared` for the inequality direction. The returned input is not the cleared numerator. The attestation relation has no `ceil` value.

`stable_dominates_cp_open_named` in `rocq/curve/StableSwap.v` is stated and unproved. It is not a missing implementation check.

## Crates with no quote, basket, or ledger function

`action`, `chain`, `config`, `discover`, `era`, `eth-p2p`, `filter`, `journal`, `observability`, `oracle`, `peer`, `pipeline`, `spot`, `store`, `store-model`, `survey`, and `trade` do not implement these theorems. `searcher` enumerates paths. It does not score them by the ranking cross product or by `best_quote`. `venue::fit::domain::bisect_local` walks a pool quote until the quote is exhausted. That is not the basket cost in `rocq/search/Bisect.v`.

## `rocq/curve/ConstantProduct.v`

Exercised: `cp_den_pos`, `cp_zero_input`, `cp_monotone`, `cp_bounded`, `cp_strict_monotone` (floor can stay flat), `cp_subadditive` (floor can pay more for the joined input), `fee_den_pos`, `fee_den_drops_input`, `fee_residual_output`, `depletion_input_reserve`, `depletion_output_reserve`, `depletion_combined`, `retained_split_pays_less`, `retained_split_gap_pos`, `retained_split_no_gap_without_fee`, `retained_split_no_gap_on_zero_piece`, `retained_order_denominators_differ`. The catalog also names the definitions `cp_num`, `cp_den`, `fee_num`, and `fee_den`.

Not exercised:

- `cp_invariant`, `cp_inverse_round_trip`, `cp_forward_of_inverse`, `cp_backward_monotone`. `product_out` returns the floor. `backward_input` returns the ceiling. Neither returns the cleared product or the cleared inverse.
- `cp_midpoint_concave`, `cp_spot_upper`, `cp_gap_exact`, `cp_gap_quadratic`, `cp_average_rate_decreasing`, `cp_marginal_decreasing`. No quote function returns the spot, the gap, or the marginal.
- `fee_product_growth`, `fee_round_trip_shortfall`, `fee_shortfall_factors`, `fee_round_trip_exact`. `round_trip_shortfall` is the ledger shortfall in `rocq/route/Ledger.v`, already exercised. These four factorizations are a different polynomial and have no function of their own.

The cleared form of `cp_subadditive` is not attested. The floor quote does not satisfy it, and no crate function returns the cleared comparison.

## `rocq/curve/StableSwap.v`

Exercised: `stable_peg`. `fitter::predict::stable::stable_d` on two equal positive reserves returns `2 * reserve` for positive amplification.

Not exercised:

- `stable_zero_A_equation`, `stable_zero_A_same_product`. `stable_d` returns `None` unless the amplification is positive, so the zero-amplification collapse cannot be called.
- `product_output_is_constant_product`. The identity is the fee-free product. `product_out` is its floor.

## `rocq/curve/WeightedPool.v`

Exercised: `equal_exponents_collapse`, `unit_weights_are_product`. Equal weights call `product_out`.

Not exercised: `preserving_output_unique`, `preserving_output_shrinks`, `weight_marginal_falls`. Unequal weights use an 80-digit floor power. That approximation is not the invariant-preserving trade.

## `rocq/curve/CubicStable.v`

Not exercised: `cubic_inv_factored`, `cubic_inv_increasing_a`, `cubic_preserving_shrinks`. `fitter::predict::spline::cubic_quote` is a Hermite spline. It is not `cubic_inv`.

## `rocq/curve/MultiTick.v`

Not exercised: `kink_second_tick_under_tangent`, `kink_bound_fails_when_slope_rises`. No function compares a second tick with the ending tangent.

## `rocq/curve/Concentrated.v`

Not exercised: `tick_is_constant_product`, `tick_subadditive`, `scaled_reserves_upper`, `scaled_reserves_lower`. `concentrated_out` walks initialized ticks. It does not expose one tick's virtual reserves as a constant-product quote the test can call without rebuilding that algebra.

## `rocq/fit/Hyperbola.v`

Exercised: `hyperbola_output_unique`, `two_point_monotone`, `hyp_strict_mono` (the floor can stay flat from input 4 to 5 on samples `(2, 4)` and `(4, 6)`), `hyp_backward_monotone` through `hyperbola_in`.

Not exercised: `hyp_below_asymptote`, `hyp_monotone`, `hyp_secant_identity`, `hyp_secants_fall`, `hyp_secant_ge_right_derivative`, `hyp_left_derivative_ge_secant`, `hyperbola_third_point`, `hyperbola_off_curve`, `two_point_positive`, `hyp_backward`. `hyp_backward` is the identity `x * (A - y) = y * B`. `hyperbola_in` is the floor of the two-point backward map, not that identity.

## `rocq/fit/Join.v`

Not exercised: `linear_kink_cross`, `hyp_values_meet`, `hyp_join_slopes`, `hyp_join_concave`. No function joins two concave pieces and returns the cross secant.

## `rocq/fit/Minorant.v`

Not exercised: `terminal_under_knot`, `minorant_terminal_le_sample`, `slope_iff_under_extension`, `sample_slopes_rise`, `ray_is_concave`, `greedy_is_concave`, `ray_under_samples`, `greedy_under_samples`, `ray_and_greedy_incomparable`, `efficiency_prefix_caps_terminal`, `no_pointwise_greatest_minorant`, `binding_average_is_seven`, `ray_meets_capacity`, `greedy_below_capacity`, `ray_piece_concave`. No minorant, ray, or prefix-efficiency function exists.

## `rocq/fit/Merge.v`

Exercised: `greedy_dominates_split`, `cap_increment_bounded`, `greedy_knots_concave`, through `merge` and `quote`.

Not exercised: `separate_curves_are_concave`, `pointwise_max_values`, `pointwise_max_kinks_up`. Those are about the pointwise maximum. `merge` takes the steeper slope first. It does not return the pointwise maximum.

## `rocq/fit/Piecewise.v`

Exercised: `chord_point_balances`, `flat_tail_constant`, `flat_tail_constant_ends`, `flat_above_capacity`, `inverse_on_piece`, `inverse_unique_on_piece`.

Not exercised: `span_left_ge_long`, `span_long_ge_right`, `three_increasing`, `concave_above_chord`, `interpolant_under_concave`, `swap_slopes_rise`, `flat_tail_slope`, `flat_tail_capacity`, `origin_extension`. `chord_quote` is the chord. The concavity theorems compare that chord with a concave function the crate does not take as an argument. `segments_from_knots` lowers a rising secant. That is not `swap_slopes_rise`.

## `rocq/route/Basket.v`

Exercised: `support_monotone`, `zero_count_supported`, `negative_holding_supports_no_nonnegative`, `past_last_fails`, `nonnegative_count_needs_holding`, `negative_count_means_negative_holding`, `last_count_is_div`, `div_negative_iff_holding`, `last_count_monotone`, `count_is_min`, `basket_count_monotone`, `fixed_cost_comparison`, `uneven_split_lowers_the_count`.

Not exercised: `slack_leg`, `binding_leg`. `supported` is `count * weight <= holding`. The strict product `count * weight < holding` is not a function.

## `rocq/route/Hub.v`

Exercised: every theorem in the file. `two_hub_strict_monotone` is the positive-multiplier witness in `two_hub_increase_factors`, where the cleared cross product rises by 2.

## `rocq/route/Impact.v`

Not exercised: `impact_ceiling_iff`, `impact_ceiling_input`, `impact_ceiling_output`, `impact_output_under_ceiling`. `simulate::impact` is `1 - retained` on a priced route. It is not the constant-product ceiling `k * dx / (x + k * dx)`.

## `rocq/route/Ledger.v`

Exercised: `trading_input_step`, `trading_set_combines`, `trading_set_either_order`, `trading_set_sum_commutes`, `trading_set_round_trip`, `trading_set_round_trip_exact`, `trading_set_round_trip_den_pos`, `trading_set_round_trip_pos`, `separate_quotes_exceed_net` (cleared through `fee_num` and `fee_den`; the floor receipt from `quote_out` can break it), `three_coin_orders_differ`.

Not exercised: `trading_set_on_level`. The level-set product is not what `TradingSet::receipt` returns.

## `rocq/route/Leontief.v`

Not exercised: `le_every_cap`, `past_the_min_breaks_a_cap`, `need_downward_closed`, `leontief_leg_monotone`, `leontief_below_balance`, `leontief_above_balance`, `nleg_balance_maximizes`. `basket_count` is the minimum of floor quotients `holding / weight`. It is not a Leontief cap list, and it is not the balance that maximizes the multi-leg objective.

## `rocq/route/MultiHop.v`

Exercised: `hop_zero_input`, `hop_den_pos`, `hop_monotone`, `hop_strict_monotone`, `two_hop_subadditive`.

Not exercised: `compose_subadditive`. The theorem quantifies over an arbitrary monotone subadditive outer quote. No crate function takes two such quotes and composes them.

## `rocq/route/Routing.v`

Exercised: every theorem in the file, through `linear_social`, `pigou_cost`, and the Braess split.

## `rocq/route/Split.v`

Not exercised: `cp_split_ratio_monotone`, `cp_split_ratio_strict`. No function returns the constant-product split ratio.

## `rocq/search/Bisect.v`

Exercised: `threshold_exists`, `joint_threshold_is_min`. `optimize` returns the last funded count on one budget, and the smaller of two budgets.

Not exercised: `threshold_unique`, `bisection_terminal`, `bisection_shrinks_the_bracket`, `basket_backward_monotone`. The bracket step is private in `optimizer` `fund`. The tests see the final count, not the bracket.

## `rocq/search/Conduit.v`

Not exercised: `best_quote_dominates`, `corner_split_is_first_leg`, `parallel_copies_dominate`, `parallel_split_beats_corner`. No function picks the maximum of a list of constant-product quotes. `parallel_copies_dominate` is `cp_subadditive`. The floor quote does not inherit it.

## `rocq/search/Ranking.v`

Exercised: `capacity_efficiency_diverge`, `multileg_beats_direct` through `product_num`, `product_den`, `hop_num`, `hop_den`, and `larger_cross_wins`. `dropping_a_better_candidate_loses` through `optimize` on the generous conduit and the deep conduit.

Not exercised: `candidate_order_irrelevant`. `label_choice` is the three-key maximum already attested in `rocq/route/Hub.v`. Nothing in the searcher ignores the order of two ranked quotes.
