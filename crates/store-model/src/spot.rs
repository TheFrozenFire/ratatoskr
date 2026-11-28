//! One token in one numeraire.

use alloy_primitives::Address;
use num_bigint::BigInt;

/// Numeraire raw units per token raw unit, as `numer / denom`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rate {
    pub numer: BigInt,
    pub denom: BigInt,
}

/// The sale of one token into one numeraire, sampled at half the conduit width.
///
/// `sale` is raw numeraire per raw token. `other` is the opposite direction,
/// inverted into those same units, and is absent when that direction has no
/// slope. `hops` is the number of conduits on the sale. `block` is the earliest
/// pair conduit on the sale. A price with no conduit block stores block 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub token: Address,
    pub numeraire: Address,
    pub sale: Rate,
    pub other: Option<Rate>,
    pub hops: u8,
    pub block: u64,
}
