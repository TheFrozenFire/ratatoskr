//! Attestations that a Rust test locks a `defi-proofs` statement.
//!
//! A test records the path inside `defi-proofs`, the theorem or
//! definition name, and whether it checks that statement (`cleared`),
//! the integer floor of it (`floor`), or the integer ceiling (`ceil`).
//! The attribute submits one record per theorem into [`ATTESTATIONS`].
//! [`emit`] prints those records as JSON lines.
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

/// Theorem names in a catalog of JSON lines.
pub fn catalog_theories(catalog: &str) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    for line in catalog.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let Some(theory) = value.get("theory").and_then(|item| item.as_str()) {
            names.insert(theory.to_string());
        }
    }
    names
}

/// Backtick names in the "Not exercised" part of each file section.
pub fn unexercised_theories(markdown: &str) -> std::collections::BTreeSet<String> {
    section_theories(markdown, false)
}

/// Backtick names in the "Exercised" part of each file section.
pub fn exercised_theories(markdown: &str) -> std::collections::BTreeSet<String> {
    section_theories(markdown, true)
}

fn section_theories(markdown: &str, exercised: bool) -> std::collections::BTreeSet<String> {
    let mut names = std::collections::BTreeSet::new();
    let mut in_file = false;
    let mut in_part = false;
    for line in markdown.lines() {
        if line.starts_with("## `rocq/") {
            in_file = true;
            in_part = false;
            continue;
        }
        if !in_file {
            continue;
        }
        if line.starts_with("## ") {
            in_file = false;
            in_part = false;
            continue;
        }
        if line.starts_with("Exercised:") {
            in_part = exercised;
            if exercised {
                collect_ticks(line, &mut names);
            }
            continue;
        }
        if line.starts_with("Not exercised:") || line.starts_with("Not exercised") {
            in_part = !exercised;
            continue;
        }
        if in_part && exercised && line.trim().is_empty() {
            in_part = false;
            continue;
        }
        if in_part && (exercised || line.trim_start().starts_with("- ")) {
            collect_ticks(line, &mut names);
        }
    }
    names
}

fn collect_ticks(line: &str, names: &mut std::collections::BTreeSet<String>) {
    let mut rest = line;
    while let Some(start) = rest.find('`') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('`') else {
            break;
        };
        let name = &rest[..end];
        rest = &rest[end + 1..];
        if !name.is_empty()
            && !name.contains('/')
            && !name.contains('.')
            && !name.contains(' ')
            && name
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        {
            names.insert(name.to_string());
        }
    }
}

/// Names the gap list still calls unexercised, and exercised names missing from the catalog.
pub fn gap_mismatches(catalog: &str, markdown: &str) -> Vec<String> {
    let present = catalog_theories(catalog);
    let mut mismatches = Vec::new();
    for name in unexercised_theories(markdown) {
        if present.contains(&name) {
            mismatches.push(format!(
                "{name} is attested and still listed as unexercised"
            ));
        }
    }
    for name in exercised_theories(markdown) {
        if !present.contains(&name) {
            mismatches.push(format!(
                "{name} is listed as exercised and has no attestation"
            ));
        }
    }
    mismatches.sort();
    mismatches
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

    #[test]
    fn a_gap_list_matches_a_catalog_when_the_names_agree() {
        let catalog = "\
{\"module\":\"m\",\"path\":\"rocq/curve/ConstantProduct.v\",\"relation\":\"floor\",\"test\":\"t\",\"theory\":\"cp_monotone\"}
";
        let markdown = "\
## `rocq/curve/ConstantProduct.v`

Exercised: `cp_monotone`.

Not exercised:

- `cp_invariant`
";
        assert!(gap_mismatches(catalog, markdown).is_empty());
        let stale = "\
## `rocq/curve/ConstantProduct.v`

Exercised: `cp_bounded`.

Not exercised:

- `cp_monotone`
";
        let mismatches = gap_mismatches(catalog, stale);
        assert_eq!(mismatches.len(), 2);
    }
}
