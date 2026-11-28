//! A reference price is the sale of a token into a numeraire.
//!
//! The price is the opening slope of the pool that pays the most on that first
//! piece, as raw output over raw width. The other direction is stored beside
//! it, inverted into those same units. A direct sale is kept when the
//! directions disagree. One
//! hub is used only when the direct conduit is absent, and only when its two
//! directions agree within a factor of two. Native ETH copies wrapped ETH.
//! This crate does not read a feed answer.

mod price;
mod run;

pub use price::{mainnet_numeraires, price, rank_hubs, CustodialWrap, Edge, USDC, WETH};
pub use run::{conduit_edges, run};
pub use store_model::{Rate, Spot};
