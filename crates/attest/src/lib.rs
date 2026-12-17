//! Attestations that a Rust test locks a `defi-proofs` statement.
//!
//! A test records the path inside `defi-proofs`, the theorem or
//! definition name, and whether it checks that statement (`cleared`)
//! or the integer floor of it (`floor`). The attribute submits one
//! record per theorem into [`ATTESTATIONS`]. [`emit`] prints those
//! records as JSON lines.
//!
//! ```text
//! cargo test -p fitter -p routing --lib list_defi_proofs_attestations -- --nocapture --exact
//! ```

use std::cmp::Ordering;
use std::io::{self, Write};

pub use attest_macro::defi_proofs;
pub use linkme::distributed_slice;

#[doc(hidden)]
pub extern crate linkme;

/// One theorem a test locks.
#[derive(Clone, Copy, Debug)]
pub struct Attestation {
    pub module_path: &'static str,
    pub test: &'static str,
    pub path: &'static str,
    pub theory: &'static str,
    pub relation: &'static str,
}

#[distributed_slice]
pub static ATTESTATIONS: [Attestation] = [..];

/// JSON lines, sorted by path, theorem, relation, then test.
pub fn write_attestations(mut out: impl Write) -> io::Result<()> {
    let mut rows: Vec<&Attestation> = ATTESTATIONS.iter().collect();
    rows.sort_by(|left, right| {
        path_order(left, right)
            .then_with(|| left.theory.cmp(right.theory))
            .then_with(|| left.relation.cmp(right.relation))
            .then_with(|| left.module_path.cmp(right.module_path))
            .then_with(|| left.test.cmp(right.test))
    });
    for row in rows {
        serde_json::to_writer(
            &mut out,
            &serde_json::json!({
                "module": row.module_path,
                "test": row.test,
                "path": row.path,
                "theory": row.theory,
                "relation": row.relation,
            }),
        )?;
        writeln!(out)?;
    }
    Ok(())
}

fn path_order(left: &Attestation, right: &Attestation) -> Ordering {
    left.path.cmp(right.path)
}

/// Print [`write_attestations`] to standard output.
pub fn emit() {
    write_attestations(io::stdout()).expect("attestation list");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[distributed_slice(ATTESTATIONS)]
    static SAMPLE: Attestation = Attestation {
        module_path: "attest::tests",
        test: "sample",
        path: "rocq/curve/ConstantProduct.v",
        theory: "cp_monotone",
        relation: "cleared",
    };

    #[test]
    fn a_submitted_record_is_a_json_line() {
        let _ = SAMPLE;
        let mut buf = Vec::new();
        write_attestations(&mut buf).expect("write");
        let text = String::from_utf8(buf).expect("utf8");
        assert!(text.contains(
            "\"module\":\"attest::tests\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"cleared\",\"test\":\"sample\",\"theory\":\"cp_monotone\""
        ));
    }
}
