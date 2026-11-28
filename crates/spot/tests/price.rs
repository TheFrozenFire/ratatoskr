//! A reference price is the opening slope of the pool that pays the most.

use alloy_primitives::Address;
use num_bigint::BigInt;
use routing::{Action, SlopeSegment};
use spot::{price, rank_hubs, CustodialWrap, Edge, Rate, Spot};

fn addr(byte: u8) -> Address {
    let mut raw = [0_u8; 20];
    raw[19] = byte;
    Address::from(raw)
}

fn segment(width: i64, output: i64) -> SlopeSegment {
    piece(width, output, 1)
}

fn piece(width: i64, output: i64, pool: u8) -> SlopeSegment {
    let mut id = [0_u8; 32];
    id[31] = pool;
    SlopeSegment {
        width: BigInt::from(width),
        output: BigInt::from(output),
        action: Action { kind: 1, pool: id },
    }
}

fn edge(from: Address, to: Address, width: i64, output: i64, block: u64) -> Edge {
    edge_parts(from, to, &[(width, output)], block)
}

fn edge_parts(from: Address, to: Address, parts: &[(i64, i64)], block: u64) -> Edge {
    Edge {
        token_in: from,
        token_out: to,
        block: Some(block),
        segments: parts
            .iter()
            .copied()
            .map(|(width, output)| segment(width, output))
            .collect(),
    }
}

fn of(spots: &[Spot], token: Address, numeraire: Address) -> Option<&Spot> {
    spots
        .iter()
        .find(|spot| spot.token == token && spot.numeraire == numeraire)
}

fn assert_rate(rate: &Rate, numer: i64, denom: i64) {
    assert_eq!(rate.numer, BigInt::from(numer));
    assert_eq!(rate.denom, BigInt::from(denom));
}

#[test]
fn a_direct_sale_is_the_opening_slope() {
    let numeraire = addr(1);
    let token = addr(2);
    let edges = vec![
        edge(numeraire, token, 100, 200, 10),
        edge(token, numeraire, 200, 100, 40),
    ];
    let spots = price(&edges, 3, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("direct sale");
    assert_rate(&spot.sale, 100, 200);
    assert_rate(spot.other.as_ref().expect("other direction"), 100, 200);
    assert_eq!(spot.hops, 1);
    assert_eq!(spot.block, 40);
}

#[test]
fn the_opening_segment_sets_the_price() {
    let numeraire = addr(1);
    let token = addr(2);
    let edges = vec![edge_parts(
        token,
        numeraire,
        &[(10, 1_000), (1_000, 1_000)],
        8,
    )];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("opening");
    assert_rate(&spot.sale, 1_000, 10);
    assert!(spot.other.is_none());
}

#[test]
fn a_later_piece_of_the_same_pool_does_not_set_the_price() {
    let numeraire = addr(1);
    let token = addr(2);
    let edges = vec![Edge {
        token_in: token,
        token_out: numeraire,
        block: Some(8),
        segments: vec![
            piece(10, 100, 1),
            piece(1_000, 500, 2),
            piece(100_000, 800, 2),
        ],
    }];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("payer");
    assert_rate(&spot.sale, 500, 1_000);
}

#[test]
fn equal_opening_output_keeps_the_steeper_slope() {
    let numeraire = addr(1);
    let token = addr(2);
    let edges = vec![Edge {
        token_in: token,
        token_out: numeraire,
        block: Some(8),
        segments: vec![piece(10, 100, 1), piece(20, 100, 2)],
    }];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("steeper");
    assert_rate(&spot.sale, 100, 10);
}

#[test]
fn a_direct_sale_without_the_other_direction_is_a_spot() {
    let numeraire = addr(1);
    let token = addr(2);
    let edges = vec![edge(token, numeraire, 10, 4, 6)];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("sale");
    assert_rate(&spot.sale, 4, 10);
    assert!(spot.other.is_none());
    assert_eq!(spot.hops, 1);
    assert_eq!(spot.block, 6);
}

#[test]
fn the_other_direction_alone_is_not_a_spot() {
    let numeraire = addr(1);
    let token = addr(2);
    let edges = vec![edge(numeraire, token, 10, 4, 6)];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    assert!(of(&spots, token, numeraire).is_none());
}

#[test]
fn a_direct_sale_keeps_its_slope_when_the_other_direction_disagrees() {
    let numeraire = addr(1);
    let token = addr(2);
    let edges = vec![
        edge(token, numeraire, 10, 100, 4),
        edge(numeraire, token, 10, 10, 1),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("sale");
    assert_rate(&spot.sale, 100, 10);
    assert_rate(spot.other.as_ref().expect("other"), 10, 10);
    assert_eq!(spot.hops, 1);
}

#[test]
fn one_hub_is_the_price_when_the_direct_conduit_is_missing() {
    let numeraire = addr(1);
    let hub = addr(2);
    let token = addr(3);
    let edges = vec![
        edge(token, hub, 2, 4, 13),
        edge(hub, numeraire, 3, 6, 11),
        edge(numeraire, hub, 4, 2, 1),
        edge(hub, token, 4, 2, 2),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("one hub");
    assert_rate(&spot.sale, 24, 6);
    assert_rate(spot.other.as_ref().expect("other"), 16, 4);
    assert_eq!(spot.hops, 2);
    assert_eq!(spot.block, 11);
}

#[test]
fn a_path_through_a_token_that_is_not_a_hub_is_not_a_spot() {
    let numeraire = addr(1);
    let through = addr(2);
    let token = addr(3);
    let hub = addr(4);
    let mut edges = vec![
        edge(numeraire, through, 10, 10, 1),
        edge(through, numeraire, 10, 10, 1),
        edge(through, token, 10, 10, 1),
        edge(token, through, 10, 10, 1),
    ];
    for byte in 10..15 {
        edges.push(edge(hub, addr(byte), 10, 10, 1));
        edges.push(edge(addr(byte), hub, 10, 10, 1));
    }
    let spots = price(&edges, 5, 32, &[numeraire], None);
    assert!(of(&spots, token, numeraire).is_none());
    assert!(rank_hubs(&edges, 5, 32).contains(&hub));
    assert!(!rank_hubs(&edges, 5, 32).contains(&through));
}

#[test]
fn two_hubs_are_not_a_spot() {
    let numeraire = addr(1);
    let left = addr(2);
    let right = addr(3);
    let token = addr(4);
    let edges = vec![
        edge(numeraire, left, 10, 10, 10),
        edge(left, right, 10, 10, 40),
        edge(right, token, 10, 10, 25),
        edge(token, right, 10, 10, 12),
        edge(right, left, 10, 10, 8),
        edge(left, numeraire, 10, 10, 30),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    assert!(of(&spots, token, numeraire).is_none());
}

#[test]
fn a_direct_conduit_wins_over_a_hub() {
    let numeraire = addr(1);
    let hub = addr(2);
    let token = addr(3);
    let edges = vec![
        edge(token, numeraire, 10, 10, 5),
        edge(numeraire, token, 10, 10, 4),
        edge(token, hub, 10, 20, 3),
        edge(hub, numeraire, 10, 10, 2),
        edge(numeraire, hub, 10, 10, 2),
        edge(hub, token, 10, 10, 2),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("direct");
    assert_rate(&spot.sale, 10, 10);
    assert_eq!(spot.hops, 1);
    assert_eq!(spot.block, 5);
}

#[test]
fn a_hub_outside_the_band_is_not_a_spot() {
    let numeraire = addr(1);
    let hub = addr(2);
    let token = addr(3);
    let edges = vec![
        edge(token, hub, 1, 3, 3),
        edge(hub, numeraire, 1, 1, 4),
        edge(numeraire, hub, 1, 1, 5),
        edge(hub, token, 1, 1, 6),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    assert!(of(&spots, token, numeraire).is_none());
}

#[test]
fn a_hub_at_the_band_is_a_spot() {
    let numeraire = addr(1);
    let hub = addr(2);
    let token = addr(3);
    let edges = vec![
        edge(token, hub, 1, 2, 3),
        edge(hub, numeraire, 1, 1, 4),
        edge(numeraire, hub, 1, 1, 5),
        edge(hub, token, 1, 1, 6),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("band");
    assert_rate(&spot.sale, 2, 1);
    assert_rate(spot.other.as_ref().expect("other"), 1, 1);
    assert_eq!(spot.hops, 2);
}

#[test]
fn the_hub_closest_to_agreement_wins() {
    let numeraire = addr(1);
    let wide = addr(2);
    let close = addr(3);
    let token = addr(4);
    let edges = vec![
        edge(token, wide, 2, 3, 10),
        edge(wide, numeraire, 1, 1, 20),
        edge(numeraire, wide, 1, 1, 1),
        edge(wide, token, 1, 1, 1),
        edge(token, close, 5, 6, 30),
        edge(close, numeraire, 1, 1, 40),
        edge(numeraire, close, 1, 1, 1),
        edge(close, token, 1, 1, 1),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("closer hub");
    assert_rate(&spot.sale, 6, 5);
    assert_eq!(spot.block, 30);
    assert_eq!(spot.hops, 2);
}

#[test]
fn equal_agreement_keeps_the_lower_hub() {
    let numeraire = addr(1);
    let low = addr(2);
    let high = addr(4);
    let token = addr(3);
    let edges = vec![
        edge(token, low, 2, 3, 40),
        edge(low, numeraire, 1, 1, 50),
        edge(numeraire, low, 1, 1, 1),
        edge(low, token, 1, 1, 1),
        edge(token, high, 2, 3, 10),
        edge(high, numeraire, 1, 1, 12),
        edge(numeraire, high, 1, 1, 1),
        edge(high, token, 1, 1, 1),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("lower hub");
    assert_eq!(spot.block, 40);
    assert_rate(&spot.sale, 3, 2);
}

#[test]
fn a_hub_needs_both_directions_of_both_legs() {
    let numeraire = addr(1);
    let hub = addr(2);
    let token = addr(3);
    let edges = vec![
        edge(token, hub, 1, 1, 3),
        edge(hub, numeraire, 1, 1, 4),
        edge(numeraire, hub, 1, 1, 5),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    assert!(of(&spots, token, numeraire).is_none());
}

#[test]
fn a_conduit_with_no_width_leaves_the_hub() {
    let numeraire = addr(1);
    let hub = addr(2);
    let token = addr(3);
    let edges = vec![
        edge(token, numeraire, 0, 5, 9),
        edge(token, hub, 1, 1, 3),
        edge(hub, numeraire, 1, 1, 4),
        edge(numeraire, hub, 1, 1, 5),
        edge(hub, token, 1, 1, 6),
    ];
    let spots = price(&edges, 1, 32, &[numeraire], None);
    let spot = of(&spots, token, numeraire).expect("hub");
    assert_eq!(spot.hops, 2);
    assert_rate(&spot.sale, 1, 1);
}

#[test]
fn a_numeraire_is_a_hub_below_the_floor() {
    let wrapped = addr(1);
    let usdc = addr(2);
    let token = addr(3);
    let edges = vec![
        edge(token, wrapped, 1, 1, 15),
        edge(wrapped, token, 1, 1, 16),
        edge(wrapped, usdc, 1, 1, 17),
        edge(usdc, wrapped, 1, 1, 18),
    ];
    let spots = price(&edges, 100, 32, &[wrapped, usdc], None);
    let spot = of(&spots, token, usdc).expect("through the other numeraire");
    assert_eq!(spot.hops, 2);
    assert_rate(&spot.sale, 1, 1);
    assert_rate(spot.other.as_ref().expect("other"), 1, 1);
    assert_eq!(spot.block, 15);
    assert!(of(&spots, wrapped, wrapped).is_none());
    assert!(of(&spots, usdc, usdc).is_none());
}

#[test]
fn native_eth_copies_the_wrapped_price() {
    let native = addr(0);
    let wrapped = addr(1);
    let usdc = addr(2);
    let edges = vec![
        edge(native, wrapped, 1, 100, 99),
        edge(native, usdc, 10, 1, 98),
        edge(wrapped, usdc, 10, 40, 15),
        edge(usdc, wrapped, 20, 10, 21),
    ];
    let spots = price(
        &edges,
        1,
        32,
        &[wrapped, usdc],
        Some(CustodialWrap { native, wrapped }),
    );
    let in_wrapped = of(&spots, native, wrapped).expect("identity");
    assert_rate(&in_wrapped.sale, 1, 1);
    assert_rate(in_wrapped.other.as_ref().expect("other"), 1, 1);
    assert_eq!(in_wrapped.hops, 1);
    assert_eq!(in_wrapped.block, 0);
    let copied = of(&spots, native, usdc).expect("copy");
    let source = of(&spots, wrapped, usdc).expect("wrapped");
    assert_rate(&copied.sale, 40, 10);
    assert_rate(copied.other.as_ref().expect("other"), 20, 10);
    assert_eq!(copied.hops, source.hops);
    assert_eq!(copied.block, source.block);
    assert_eq!(copied.hops, 1);
    assert_eq!(copied.block, 15);
}

#[test]
fn hubs_keep_the_lower_token_when_the_counts_match() {
    let low = addr(1);
    let high = addr(2);
    let edges = vec![
        edge(low, addr(3), 10, 10, 1),
        edge(high, addr(4), 10, 10, 1),
    ];
    assert_eq!(rank_hubs(&edges, 1, 1), vec![low]);
}

#[test]
fn the_mainnet_numeraires_are_wrapped_eth_and_usdc() {
    assert_eq!(spot::mainnet_numeraires(), vec![spot::WETH, spot::USDC]);
}
