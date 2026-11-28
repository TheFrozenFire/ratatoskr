//! The opening sale slope of the pool that pays the most.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use alloy_primitives::{address, Address};
use num_bigint::BigInt;
use routing::SlopeSegment;
use store_model::{Rate, Spot};

/// Wrapped ETH. A numeraire. Not a feed answer.
pub const WETH: Address = address!("0xC02aaA39b223FE8D0A0e5C4F27eAD9083C756Cc2");

/// USDC. A numeraire. Not the dollar answer.
pub const USDC: Address = address!("0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48");

/// A hub path is kept when the greater direction is at most this many times the lesser.
const HUB_BAND: u32 = 2;

/// Native token and the wrapped token it claims one for one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustodialWrap {
    pub native: Address,
    pub wrapped: Address,
}

/// One stored pair conduit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub token_in: Address,
    pub token_out: Address,
    pub block: Option<u64>,
    pub segments: Vec<SlopeSegment>,
}

/// Wrapped ETH and USDC.
pub fn mainnet_numeraires() -> Vec<Address> {
    vec![WETH, USDC]
}

/// Rank tokens by how many conduits name them.
///
/// Each direction counts for both of its tokens. A token below `floor` is left
/// out. Equal counts keep the lower token. `limit` keeps the highest ranks.
pub fn rank_hubs<'a>(
    edges: impl IntoIterator<Item = &'a Edge>,
    floor: usize,
    limit: usize,
) -> Vec<Address> {
    let mut score: HashMap<Address, usize> = HashMap::new();
    for edge in edges {
        if edge.token_in == edge.token_out || edge.segments.is_empty() {
            continue;
        }
        *score.entry(edge.token_in).or_default() += 1;
        *score.entry(edge.token_out).or_default() += 1;
    }
    let mut ranked: Vec<(Address, usize)> = score
        .into_iter()
        .filter(|(_, conduits)| *conduits >= floor)
        .collect();
    ranked.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    ranked.truncate(limit);
    ranked.into_iter().map(|(token, _)| token).collect()
}

/// Reference prices for every token that can sell into one of `numeraires`.
///
/// The direct conduit is the price. One hub is used only when that sale is
/// absent. Numeraires join the hub list even when they sit below `floor`.
/// Native ETH copies the wrapped token, and ETH in wrapped ETH is one for one.
/// The result is ordered by token, then numeraire.
pub fn price<'a>(
    edges: impl IntoIterator<Item = &'a Edge>,
    floor: usize,
    limit: usize,
    numeraires: &[Address],
    wrap: Option<CustodialWrap>,
) -> Vec<Spot> {
    let edges: Vec<&Edge> = edges.into_iter().collect();
    let mut hubs = rank_hubs(edges.iter().copied(), floor, limit);
    for numeraire in numeraires {
        if !hubs.contains(numeraire) {
            hubs.push(*numeraire);
        }
    }
    let book = Book::build(&edges);
    let mut tokens = BTreeSet::new();
    for (from, to) in book.lanes.keys() {
        tokens.insert(*from);
        tokens.insert(*to);
    }
    if let Some(wrap) = wrap {
        tokens.remove(&wrap.native);
    }
    let mut spots = Vec::new();
    for token in tokens {
        for numeraire in numeraires {
            if token == *numeraire {
                continue;
            }
            if let Some(spot) = reference(&book, token, *numeraire, &hubs) {
                spots.push(spot);
            }
        }
    }
    if let Some(wrap) = wrap {
        if wrap.native != wrap.wrapped {
            for numeraire in numeraires {
                if *numeraire == wrap.native {
                    continue;
                }
                if *numeraire == wrap.wrapped {
                    spots.push(identity(wrap.native, wrap.wrapped));
                    continue;
                }
                let Some(found) = spots
                    .iter()
                    .find(|spot| spot.token == wrap.wrapped && spot.numeraire == *numeraire)
                else {
                    continue;
                };
                let mut copy = found.clone();
                copy.token = wrap.native;
                spots.push(copy);
            }
        }
    }
    spots.sort_by(|left, right| {
        left.token
            .cmp(&right.token)
            .then(left.numeraire.cmp(&right.numeraire))
    });
    spots
}

fn identity(token: Address, numeraire: Address) -> Spot {
    let one = Rate {
        numer: BigInt::from(1),
        denom: BigInt::from(1),
    };
    Spot {
        token,
        numeraire,
        sale: one.clone(),
        other: Some(one),
        hops: 1,
        block: 0,
    }
}

struct Lane<'a> {
    block: Option<u64>,
    segments: &'a [SlopeSegment],
}

struct Book<'a> {
    lanes: HashMap<(Address, Address), Lane<'a>>,
}

impl<'a> Book<'a> {
    fn build(edges: &[&'a Edge]) -> Self {
        let mut lanes = HashMap::new();
        for edge in edges {
            if edge.token_in == edge.token_out || edge.segments.is_empty() {
                continue;
            }
            lanes.insert(
                (edge.token_in, edge.token_out),
                Lane {
                    block: edge.block,
                    segments: &edge.segments,
                },
            );
        }
        Self { lanes }
    }

    fn get(&self, from: Address, to: Address) -> Option<&Lane<'_>> {
        self.lanes.get(&(from, to))
    }
}

fn reference(book: &Book, token: Address, numeraire: Address, hubs: &[Address]) -> Option<Spot> {
    if let Some(spot) = direct(book, token, numeraire) {
        return Some(spot);
    }
    let mut chosen: Option<Candidate> = None;
    for hub in hubs {
        if *hub == token || *hub == numeraire {
            continue;
        }
        let Some(hit) = through_hub(book, token, numeraire, *hub) else {
            continue;
        };
        let take = match &chosen {
            None => true,
            Some(current) => match spread_cmp(&hit.spread, &current.spread) {
                Ordering::Less => true,
                Ordering::Greater => false,
                Ordering::Equal => *hub < current.hub,
            },
        };
        if take {
            chosen = Some(Candidate {
                hub: *hub,
                spread: hit.spread,
                spot: hit.spot,
            });
        }
    }
    chosen.map(|candidate| candidate.spot)
}

struct Candidate {
    hub: Address,
    spread: (BigInt, BigInt),
    spot: Spot,
}

struct HubHit {
    spread: (BigInt, BigInt),
    spot: Spot,
}

fn direct(book: &Book, token: Address, numeraire: Address) -> Option<Spot> {
    let lane = book.get(token, numeraire)?;
    let sale = opening(lane.segments)?;
    let other = book
        .get(numeraire, token)
        .and_then(|back| opening(back.segments))
        .map(|rate| invert(&rate));
    Some(Spot {
        token,
        numeraire,
        sale,
        other,
        hops: 1,
        block: lane.block.unwrap_or(0),
    })
}

fn through_hub(book: &Book, token: Address, numeraire: Address, hub: Address) -> Option<HubHit> {
    let token_hub = book.get(token, hub)?;
    let hub_numeraire = book.get(hub, numeraire)?;
    let numeraire_hub = book.get(numeraire, hub)?;
    let hub_token = book.get(hub, token)?;
    let sale = product(
        &opening(token_hub.segments)?,
        &opening(hub_numeraire.segments)?,
    );
    let other = invert(&product(
        &opening(numeraire_hub.segments)?,
        &opening(hub_token.segments)?,
    ));
    if !within_band(&sale, &other) {
        return None;
    }
    let spread = spread(&sale, &other);
    Some(HubHit {
        spread,
        spot: Spot {
            token,
            numeraire,
            sale,
            other: Some(other),
            hops: 2,
            block: earlier(token_hub.block, hub_numeraire.block),
        },
    })
}

/// Opening slope of the pool that pays the most on its first piece.
///
/// The conduit is steepest-first, so the first positive piece of a pool is
/// that pool's opening. The greatest opening output wins. Equal output keeps
/// the steeper slope, then the lower pool.
fn opening(segments: &[SlopeSegment]) -> Option<Rate> {
    let zero = BigInt::from(0);
    let mut first: BTreeMap<routing::Action, &SlopeSegment> = BTreeMap::new();
    for segment in segments {
        if segment.width <= zero || segment.output <= zero {
            continue;
        }
        first.entry(segment.action).or_insert(segment);
    }
    let chosen = first.into_values().max_by(|left, right| {
        left.output.cmp(&right.output).then_with(|| {
            cross(&left.output, &left.width, &right.output, &right.width)
                .then_with(|| right.action.cmp(&left.action))
        })
    })?;
    Some(Rate {
        numer: chosen.output.clone(),
        denom: chosen.width.clone(),
    })
}

fn cross(
    left_out: &BigInt,
    left_width: &BigInt,
    right_out: &BigInt,
    right_width: &BigInt,
) -> Ordering {
    (left_out * right_width).cmp(&(right_out * left_width))
}

fn product(left: &Rate, right: &Rate) -> Rate {
    Rate {
        numer: &left.numer * &right.numer,
        denom: &left.denom * &right.denom,
    }
}

fn invert(rate: &Rate) -> Rate {
    Rate {
        numer: rate.denom.clone(),
        denom: rate.numer.clone(),
    }
}

fn within_band(sale: &Rate, other: &Rate) -> bool {
    let band = BigInt::from(HUB_BAND);
    let sale_cross = &sale.numer * &other.denom;
    let other_cross = &sale.denom * &other.numer;
    sale_cross <= &band * &other_cross && other_cross <= &band * &sale_cross
}

/// `(greater, lesser)` of the two direction crosses. Smaller is closer to one.
fn spread(sale: &Rate, other: &Rate) -> (BigInt, BigInt) {
    let left = &sale.numer * &other.denom;
    let right = &sale.denom * &other.numer;
    if left >= right {
        (left, right)
    } else {
        (right, left)
    }
}

fn spread_cmp(left: &(BigInt, BigInt), right: &(BigInt, BigInt)) -> Ordering {
    (&left.0 * &right.1).cmp(&(&right.0 * &left.1))
}

fn earlier(left: Option<u64>, right: Option<u64>) -> u64 {
    match (left, right) {
        (Some(left), Some(right)) => left.min(right),
        (Some(block), None) | (None, Some(block)) => block,
        (None, None) => 0,
    }
}
