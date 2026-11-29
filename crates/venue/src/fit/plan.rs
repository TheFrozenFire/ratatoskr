//! Capacity of one snapshot, and the knots stored on its curve.
//!
//! The knots are the pool's own quotes. This module does not choose them.

use super::domain::domain_max;
use crate::state::{join_detail, PoolState};
use alloy_primitives::{Address, B256, U256};
use chain::detail::PoolDetail;
use fitter::Formula;
use num_bigint::{BigInt, Sign};
use num_traits::Zero;

pub(super) const MAX_LEGS: usize = 4;
pub(super) const PAGE: usize = 32;

/// A domain smaller than this does not fill a sample on the work plan.
pub(crate) const SAMPLE_FLOOR: u64 = 10_000;

/// How much priced input this snapshot has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TradeCapacity {
    pub any_positive: bool,
    pub fills_sample: bool,
    pub top: U256,
}

/// Largest priced input on the snapshot, without building quote samples.
pub(crate) fn trade_capacity(detail: &PoolDetail) -> TradeCapacity {
    let mut out = TradeCapacity {
        any_positive: false,
        fills_sample: false,
        top: U256::ZERO,
    };
    let floor = U256::from(SAMPLE_FLOOR);
    let pairs = pairs_of(detail);
    for (token_in, token_out) in pairs {
        let (max_in, _) = domain_max(detail, token_in, token_out);
        if max_in.is_zero() {
            continue;
        }
        out.any_positive = true;
        if max_in >= floor {
            out.fills_sample = true;
        }
        if max_in > out.top {
            out.top = max_in;
        }
    }
    out
}

/// A snapshot can price a positive input.
///
/// A missing snapshot is kept. Zero reserves, an empty concentrated book, and
/// an uninitialized price are not. A one-wei pool is.
pub(crate) fn has_trade_size(kind: u8, id: B256, state: PoolState) -> bool {
    let (Some(immutable), Some(mutable)) = (&state.immutable, &state.mutable) else {
        return true;
    };
    let Ok(detail) = join_detail(immutable, &mutable.body, &state.ticks, kind, id) else {
        return true;
    };
    if matches!(detail, PoolDetail::Failed(_)) {
        return true;
    }
    pairs_of(&detail)
        .into_iter()
        .any(|(token_in, token_out)| !domain_max(&detail, token_in, token_out).0.is_zero())
}

pub(super) fn pairs_of(detail: &PoolDetail) -> Vec<(Address, Address)> {
    let mut tokens = legs(detail);
    tokens.truncate(MAX_LEGS);
    let mut pairs = Vec::new();
    for (i, token_in) in tokens.iter().enumerate() {
        for (j, token_out) in tokens.iter().enumerate() {
            if i != j {
                pairs.push((*token_in, *token_out));
            }
        }
    }
    pairs
}

pub(super) fn legs(detail: &PoolDetail) -> Vec<Address> {
    match detail {
        PoolDetail::ConstantProduct(pool) => vec![pool.token0, pool.token1],
        PoolDetail::Concentrated(pool) => vec![pool.token0, pool.token1],
        PoolDetail::Balancer(pool) => pool.tokens.clone(),
        PoolDetail::Curve(pool) => pool.coins.iter().map(|coin| coin.token).collect(),
        PoolDetail::Metric(pool) => vec![pool.token0, pool.token1],
        PoolDetail::Failed(_) => Vec::new(),
    }
}

/// Kept quotes of one direction, with the origin in front.
///
/// The origin chord is the price of the smallest input that pays. Inputs past
/// the last knot stay at that knot's output.
pub fn direction_knots(
    detail: &PoolDetail,
    curve: &crate::state::CurveRecord,
    token_in: Address,
    token_out: Address,
) -> Vec<(BigInt, BigInt)> {
    let _ = detail;
    stored_knots(curve, token_in, token_out)
}

pub(super) fn stored_knots(
    curve: &crate::state::CurveRecord,
    token_in: Address,
    token_out: Address,
) -> Vec<(BigInt, BigInt)> {
    let mut knots = vec![(BigInt::from(0), BigInt::from(0))];
    if curve.version != crate::state::CURVE_VERSION {
        return knots;
    }
    let Ok(fit) = fitter::decode_fit(&curve.payload) else {
        return knots;
    };
    if fit.reason != 0 {
        return knots;
    }
    let Some(direction) = fit
        .directions
        .iter()
        .find(|item| item.token_in == token_in && item.token_out == token_out)
    else {
        return knots;
    };
    let Formula::Chord { knots: kept } = &direction.formula else {
        return knots;
    };
    for (input, output) in kept {
        if input.sign() != Sign::Plus || output.sign() == Sign::Minus {
            continue;
        }
        if knots.last().is_some_and(|last| input <= &last.0) {
            continue;
        }
        knots.push((input.clone(), output.clone()));
    }
    knots
}

pub(super) fn output_at(knots: &[(BigInt, BigInt)], input: &BigInt) -> BigInt {
    if input.sign() != Sign::Plus || input.is_zero() || knots.len() < 2 {
        return BigInt::from(0);
    }
    let last = knots.last().expect("at least two knots");
    if input >= &last.0 {
        return last.1.clone();
    }
    for pair in knots.windows(2) {
        if input > &pair[1].0 {
            continue;
        }
        let span = &pair[1].0 - &pair[0].0;
        if span.is_zero() {
            return pair[0].1.clone();
        }
        let rise = &pair[1].1 - &pair[0].1;
        let dx = input - &pair[0].0;
        return &pair[0].1 + rise * dx / span;
    }
    BigInt::from(0)
}
