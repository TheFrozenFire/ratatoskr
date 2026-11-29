//! The curve stored for a pool snapshot.
//!
//! [`sample`] keeps the inputs where the pool's own quote is the curve.
//! [`estimate`] reads that curve back. [`domain`] is only the size used to
//! order work.

mod curve;
mod domain;
mod estimate;
mod plan;
mod sample;

pub use curve::{local_curve_payload, refit_curves};
pub use domain::domain_max;
pub use estimate::estimate;
pub use plan::direction_knots;

pub(crate) use plan::{has_trade_size, trade_capacity};

#[cfg(test)]
mod tests;
