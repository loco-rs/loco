//! Compile-fail tests for the `#[diagnostic::on_unimplemented]` messages on
//! Loco's public traits.
//!
//! The `.stderr` snapshots depend on the exact rustc version, so these only
//! run when `LOCO_UI_TESTS=1` is set, and fail when the active rustc is not
//! the one the snapshots were generated with (`PINNED_RUSTC`). They also
//! depend on the features, because a message lists the types that would fit:
//! run and regenerate them with every feature on,
//! `LOCO_UI_TESTS=1 TRYBUILD=overwrite cargo test --all-features --test ui`,
//! and update `PINNED_RUSTC` to the `rustc --version` that produced them.

/// `rustc --version` the `.stderr` snapshots were generated with.
const PINNED_RUSTC: &str = "rustc 1.98.1 (48a229cea 2026-09-01)";

fn rustc_version() -> String {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let version = std::process::Command::new(rustc)
        .arg("--version")
        .output()
        .unwrap();
    String::from_utf8_lossy(&version.stdout).trim().to_string()
}

#[test]
fn ui() {
    if std::env::var("LOCO_UI_TESTS").as_deref() != Ok("1") {
        eprintln!("skipping UI tests; set LOCO_UI_TESTS=1 to run them");
        return;
    }
    assert_eq!(
        rustc_version(),
        PINNED_RUSTC,
        "the snapshots are those of another rustc: run them with `cargo +1.98 test`"
    );
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}
