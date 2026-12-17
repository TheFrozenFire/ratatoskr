//! One attestation catalog from the fitter, routing, simulate, and optimizer test binaries.
//!
//! Run from the workspace: `cargo run -p attest --bin theory-catalog`.

use std::process::Command;

const PACKAGES: [&str; 4] = ["fitter", "routing", "simulate", "optimizer"];

fn main() {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    let gaps = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../THEORY_GAPS.md");
    let mut lines = Vec::new();
    for package in PACKAGES {
        let output = Command::new("cargo")
            .args([
                "test",
                "--offline",
                "--manifest-path",
                manifest.to_str().expect("manifest path"),
                "-p",
                package,
                "--lib",
                "list_defi_proofs_attestations",
                "--",
                "--nocapture",
                "--test-threads=1",
            ])
            .output()
            .expect("cargo test");
        if !output.status.success() {
            eprintln!("catalog failed for {package}");
            eprintln!("{}", String::from_utf8_lossy(&output.stderr));
            eprintln!("{}", String::from_utf8_lossy(&output.stdout));
            std::process::exit(1);
        }
        let text = String::from_utf8(output.stdout).expect("utf8");
        for line in text.lines() {
            let Some(start) = line.find('{') else {
                continue;
            };
            let json = &line[start..];
            if json.ends_with('}') {
                lines.push(json.to_string());
            }
        }
    }
    lines.sort();
    lines.dedup();
    let catalog = lines.join("\n") + "\n";
    print!("{catalog}");
    let markdown = std::fs::read_to_string(&gaps).expect("theory gaps");
    let mismatches = attest::gap_mismatches(&catalog, &markdown);
    if !mismatches.is_empty() {
        eprintln!("THEORY_GAPS.md does not match the catalog:");
        for mismatch in mismatches {
            eprintln!("{mismatch}");
        }
        std::process::exit(1);
    }
}
