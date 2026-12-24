//! Compile-fail tests for the `#[diagnostic::on_unimplemented]` messages on
//! Loco's public traits.
//!
//! The `.stderr` snapshots depend on the exact rustc version, so these only
//! run when `LOCO_UI_TESTS=1` is set, and only when the active rustc matches
//! the version the snapshots were generated with (`PINNED_RUSTC`). They also
//! depend on the features, because a message lists the types that would fit:
//! run and regenerate them with every feature on,
//! `LOCO_UI_TESTS=1 TRYBUILD=overwrite cargo test --all-features --test ui`,
//! and update `PINNED_RUSTC` to the `rustc --version` that produced them.

/// `rustc --version` the `.stderr` snapshots were generated with. Empty until
/// the snapshots are generated; empty skips the version check.
const PINNED_RUSTC: &str = "rustc 1.98.1 (48a229cea 2026-09-01)";

fn rustc_matches_pin() -> bool {
    if PINNED_RUSTC.is_empty() {
        return true;
    }
    std::process::Command::new(std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string()))
        .arg("--version")
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).trim() == PINNED_RUSTC)
}

#[test]
fn ui() {
    if std::env::var("LOCO_UI_TESTS").as_deref() != Ok("1") {
        eprintln!("skipping UI tests; set LOCO_UI_TESTS=1 to run them");
        return;
    }
    if !rustc_matches_pin() {
        eprintln!("skipping UI tests; rustc does not match PINNED_RUSTC ({PINNED_RUSTC})");
        return;
    }
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}
