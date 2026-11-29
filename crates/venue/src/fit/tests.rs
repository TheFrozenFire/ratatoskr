use super::domain::*;
use crate::catalog::UNI_V3;
use crate::state::CURVE_VERSION;
use alloy_primitives::{address, Address, B256, U256};
use chain::detail::{ConstantProduct, PoolDetail};
use store_model::UNI_V2;

#[test]
fn cp_99_buys_ninety_nine_percent_of_the_output() {
    let pool = ConstantProduct {
        kind: UNI_V2,
        id: B256::ZERO,
        pair: Address::ZERO,
        token0: address!("0000000000000000000000000000000000000001"),
        token1: address!("0000000000000000000000000000000000000002"),
        reserve0: U256::from(1_000u64),
        reserve1: U256::from(1_000u64),
        fee_pips: Some(0),
        timestamp: 0,
        flags: 0,
    };
    let (max_in, source) = cp_max(&pool, pool.token0, pool.token1);
    assert_eq!(source, "cp_99");
    assert_eq!(max_in, U256::from(99_000u64));
    let quote = PoolDetail::ConstantProduct(pool.clone())
        .quote(pool.token0, pool.token1, max_in)
        .unwrap();
    assert_eq!(quote.amount_out, U256::from(990u64));
}

#[test]
fn a_local_product_curve_stays_within_one_percent() {
    let token0 = address!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let token1 = address!("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    let detail = PoolDetail::ConstantProduct(ConstantProduct {
        kind: UNI_V2,
        id: B256::ZERO,
        pair: address!("1111111111111111111111111111111111111111"),
        token0,
        token1,
        reserve0: U256::from(1_000_000u64),
        reserve1: U256::from(2_000_000u64),
        fee_pips: Some(3000),
        timestamp: 1,
        flags: 0,
    });
    let curve = crate::state::curve_for_snapshot(&detail, 7).unwrap();
    assert_eq!(curve.version, CURVE_VERSION);
    assert_eq!(curve.generation, 7);
    let off = U256::from(2_500u64);
    for (token_in, token_out) in [(token0, token1), (token1, token0)] {
        let fitted = super::estimate(&curve, 7, token_in, token_out, off).unwrap();
        let direct = detail.quote(token_in, token_out, off).unwrap();
        assert!(within_one_percent(fitted.amount_out, direct.amount_out));
        assert!(!fitted.exhausted);
    }
    let zero = super::estimate(&curve, 7, token0, token1, U256::ZERO).unwrap();
    assert_eq!(zero.amount_out, U256::ZERO);
    assert_eq!(zero.fee_paid, U256::ZERO);
    let knots = super::direction_knots(&detail, &curve, token0, token1);
    assert!(knots.len() > 2);
    assert!(knots.len() <= 101);
    for (input, output) in knots.iter().skip(1) {
        let amount = u256_from(input);
        let direct = detail.quote(token0, token1, amount).unwrap();
        assert_eq!(direct.amount_out, u256_from(output));
    }
    for pair in knots.windows(2).skip(1) {
        let left = u256_from(&pair[0].0);
        let right = u256_from(&pair[1].0);
        if right <= left + U256::from(1u8) {
            continue;
        }
        for num in [1u8, 2] {
            let at = left + (right - left) * U256::from(num) / U256::from(3u8);
            if at <= left || at >= right {
                continue;
            }
            let fitted = super::estimate(&curve, 7, token0, token1, at).unwrap();
            let direct = detail.quote(token0, token1, at).unwrap();
            assert!(
                within_one_percent(fitted.amount_out, direct.amount_out),
                "at {at} fitted {} pool {}",
                fitted.amount_out,
                direct.amount_out
            );
        }
    }
    let last = u256_from(&knots.last().unwrap().0);
    let at_end = super::estimate(&curve, 7, token0, token1, last).unwrap();
    assert!(!at_end.exhausted);
    assert_eq!(
        at_end.amount_out,
        detail.quote(token0, token1, last).unwrap().amount_out
    );
    let past = super::estimate(&curve, 7, token0, token1, last + U256::from(1u8)).unwrap();
    assert!(past.exhausted);
    assert_eq!(past.amount_out, at_end.amount_out);
}

#[test]
fn a_local_concentrated_curve_stays_within_one_percent() {
    let token0 = address!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let token1 = address!("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    let liquidity = 1_000_000_i128;
    let detail = PoolDetail::Concentrated(chain::detail::Concentrated {
        kind: UNI_V3,
        id: B256::ZERO,
        home: Address::ZERO,
        hooks: Address::ZERO,
        token0,
        token1,
        fee_pips: Some(3000),
        protocol_fee: 0,
        tick_spacing: 60,
        sqrt_price_x96: U256::from(1u8) << 96,
        tick: 0,
        liquidity: liquidity as u128,
        next_scan: None,
        bitmaps: Vec::new(),
        ticks: vec![
            chain::detail::TickWord {
                tick: -60,
                liquidity_gross: liquidity as u128,
                liquidity_net: liquidity,
            },
            chain::detail::TickWord {
                tick: 60,
                liquidity_gross: liquidity as u128,
                liquidity_net: -liquidity,
            },
        ],
        flags: 0,
    });
    let curve = crate::state::curve_for_snapshot(&detail, 4).unwrap();
    let fit = fitter::decode_fit(&curve.payload).unwrap();
    assert_eq!(fit.reason, 0);
    assert!(fit
        .directions
        .iter()
        .all(|direction| direction.name == "chord"));
    assert_eq!(fit.directions.len(), 2);
    let off = U256::from(1_000u64);
    for (token_in, token_out) in [(token0, token1), (token1, token0)] {
        let fitted = super::estimate(&curve, 4, token_in, token_out, off).unwrap();
        let direct = detail.quote(token_in, token_out, off).unwrap();
        assert!(within_one_percent(fitted.amount_out, direct.amount_out));
    }
}

fn within_one_percent(got: U256, exact: U256) -> bool {
    if exact.is_zero() {
        return got.is_zero();
    }
    let diff = got.abs_diff(exact);
    diff * U256::from(100u8) <= exact
}

fn u256_from(value: &num_bigint::BigInt) -> U256 {
    let (_, bytes) = value.to_bytes_be();
    U256::from_be_slice(&bytes)
}
