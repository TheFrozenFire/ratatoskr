//! Routing against `defi-proofs`.
//!
//! `rocq/fit/Merge.v` `greedy_dominates_split` is the slope merge:
//! with the steeper integer slope consumed first, every other split
//! of the same input pays at most [`merge`]. `rocq/route/MultiHop.v`
//! `hop_monotone` and `hop_zero_input` are the cleared two-leg quote
//! in [`crate::hub`].

use crate::hub::{hop_den, hop_num, Leg};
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
    theory = ["hop_zero_input", "hop_den_pos", "hop_monotone"],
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
                                assert!(previous_num * &denom <= &numer * &previous_den);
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

#[test]
fn list_defi_proofs_attestations() {
    let mut buf = Vec::new();
    attest::write_attestations(&mut buf).expect("attestations");
    let text = String::from_utf8(buf).expect("utf8");
    attest::emit();
    assert_eq!(
        text,
        "\
{\"module\":\"routing::theory\",\"path\":\"rocq/fit/Merge.v\",\"relation\":\"cleared\",\"test\":\"the_steeper_slope_dominates_every_split\",\"theory\":\"greedy_dominates_split\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/MultiHop.v\",\"relation\":\"cleared\",\"test\":\"a_two_leg_quote_does_not_fall_and_zero_input_quotes_zero\",\"theory\":\"hop_den_pos\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/MultiHop.v\",\"relation\":\"cleared\",\"test\":\"a_two_leg_quote_does_not_fall_and_zero_input_quotes_zero\",\"theory\":\"hop_monotone\"}
{\"module\":\"routing::theory\",\"path\":\"rocq/route/MultiHop.v\",\"relation\":\"cleared\",\"test\":\"a_two_leg_quote_does_not_fall_and_zero_input_quotes_zero\",\"theory\":\"hop_zero_input\"}
"
    );
}
