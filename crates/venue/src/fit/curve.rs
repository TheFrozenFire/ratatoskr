//! A stored curve is the pool's own quotes at the kept inputs.

use super::plan::{pairs_of, PAGE};
use super::sample::{sample_direction, Sampled};
use crate::catalog::{kind_name, Catalog, METRIC};
use crate::state::join_detail;
use chain::detail::PoolDetail;
use fitter::{encode_fit, Formula, StoredFit};

/// Kept quotes of each direction that pays.
pub fn local_curve_payload(detail: &PoolDetail) -> Result<Vec<u8>, String> {
    let mut fits = Vec::new();
    for (token_in, token_out) in pairs_of(detail) {
        let Some(sampled) = sample_direction(detail, token_in, token_out) else {
            continue;
        };
        fits.push(stored(token_in, token_out, sampled));
    }
    Ok(encode_fit(0, &fits))
}

fn stored(
    token_in: alloy_primitives::Address,
    token_out: alloy_primitives::Address,
    sampled: Sampled,
) -> StoredFit {
    StoredFit {
        token_in,
        token_out,
        score: sampled.score,
        name: "chord".to_string(),
        formula: Formula::Chord {
            knots: sampled.knots,
        },
    }
}

/// Replace every stored curve with the kept quotes.
pub fn refit_curves(catalog: &Catalog) -> eyre::Result<u64> {
    let mut wrote = 0_u64;
    for kind in 1..=METRIC {
        let mut after = None;
        loop {
            let page = catalog.page_venues(kind, after, PAGE)?;
            if page.is_empty() {
                break;
            }
            let full = page.len() == PAGE;
            after = page.last().map(|row| row.id);
            let started = std::time::Instant::now();
            let mut curves = Vec::new();
            for row in &page {
                let state = catalog.read_state(row.kind, row.id)?;
                let (Some(immutable), Some(mutable)) =
                    (state.immutable.as_ref(), state.mutable.as_ref())
                else {
                    continue;
                };
                let detail =
                    match join_detail(immutable, &mutable.body, &state.ticks, row.kind, row.id) {
                        Ok(detail) => detail,
                        Err(_) => continue,
                    };
                let curve = crate::state::curve_for_snapshot(&detail, mutable.generation)
                    .map_err(|err| eyre::eyre!(err))?;
                curves.push(curve);
            }
            let n = curves.len() as u64;
            crate::conduit::commit_curves(catalog, &curves)?;
            wrote += n;
            observability::info!(
                kind = kind_name(kind),
                wrote = n,
                ms = started.elapsed().as_millis() as u64,
                curves = wrote,
                "refit"
            );
            if !full {
                break;
            }
        }
    }
    Ok(wrote)
}
