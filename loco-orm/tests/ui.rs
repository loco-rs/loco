//! Compile-time probes p1–p7 (SPEC §15) and the D54 Replica case. Every `p*` and
//! `replica_*` file must fail to compile, and so must the `g1_*` files (the G1 review
//! findings), the `w1_*` files (D71), the `q_*` files (D75) and the `r2_*` files
//! (migration builders); `ok_*` files must compile.
//!
//! The expected diagnostics (`.stderr`) are recorded by the verify pass, never by hand.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

#[test]
fn ui() {
    // D258: verify.sh compiles the probes once per crate, in the sqlite run; its other runs
    // (sqlite-rev, perturb, postgres) set ORM_UI_SKIP=1 and take those results.
    if std::env::var_os("ORM_UI_SKIP").is_some_and(|v| v == "1") {
        return;
    }
    let cases = trybuild::TestCases::new();
    // Probes are discovered, not listed: every `tests/ui/<prefix>_*.rs` is a compile-fail
    // group (a hand-kept list conflicted on every merge). `ok_*` must compile; `support`
    // holds shared helpers.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ui");
    let mut prefixes: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            let stem = name.strip_suffix(".rs")?;
            Some(stem.split('_').next().unwrap().to_owned())
        })
        .filter(|p| p != "ok" && p != "support")
        .collect();
    prefixes.sort();
    prefixes.dedup();
    for p in &prefixes {
        cases.compile_fail(format!("tests/ui/{p}_*.rs"));
    }
    cases.pass("tests/ui/ok_*.rs");
}
