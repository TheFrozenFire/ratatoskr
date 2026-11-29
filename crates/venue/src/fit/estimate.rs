//! Quote one direction of a stored curve.

use crate::state::{CurveRecord, CURVE_VERSION};
use alloy_primitives::{Address, B256, U256};
use chain::detail::Quote;
use num_bigint::{BigInt, Sign};

pub fn estimate(
    curve: &CurveRecord,
    generation: u64,
    token_in: Address,
    token_out: Address,
    amount_in: U256,
) -> Result<Quote, String> {
    if curve.version != CURVE_VERSION || curve.generation != generation {
        return Err("curve generation".into());
    }
    estimate_payload(
        &curve.payload,
        curve.kind,
        curve.id,
        token_in,
        token_out,
        amount_in,
    )
}

fn estimate_payload(
    payload: &[u8],
    kind: u8,
    id: B256,
    token_in: Address,
    token_out: Address,
    amount_in: U256,
) -> Result<Quote, String> {
    let curve = CurveRecord {
        kind,
        id,
        generation: 0,
        version: CURVE_VERSION,
        payload: payload.to_vec(),
    };
    let knots = super::plan::stored_knots(&curve, token_in, token_out);
    if knots.len() < 2 {
        return Err("no quote".into());
    }
    if amount_in.is_zero() {
        return Ok(Quote {
            amount_in,
            amount_out: U256::ZERO,
            fee_paid: U256::ZERO,
            exhausted: false,
        });
    }
    let input = bigint_from_u256(amount_in);
    let output = super::plan::output_at(&knots, &input);
    let last = knots.last().expect("at least two knots");
    Ok(Quote {
        amount_in,
        amount_out: u256_from_bigint(&output)?,
        fee_paid: U256::ZERO,
        exhausted: input > last.0,
    })
}

fn bigint_from_u256(value: U256) -> BigInt {
    match u128::try_from(value) {
        Ok(small) => BigInt::from(small),
        Err(_) => BigInt::from_bytes_le(Sign::Plus, &value.to_le_bytes::<32>()),
    }
}

fn u256_from_bigint(value: &BigInt) -> Result<U256, String> {
    if value.sign() == Sign::Minus {
        return Err("quote".into());
    }
    let mut limbs = [0u64; 4];
    for (index, digit) in value.magnitude().iter_u64_digits().enumerate() {
        if index == 4 {
            return Err("quote".into());
        }
        limbs[index] = digit;
    }
    Ok(U256::from_limbs(limbs))
}
