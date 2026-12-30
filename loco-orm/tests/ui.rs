//! Compile-time probes p1–p7 (SPEC §15) and the Replica case. Every `p*` and
//! `replica_*` file must fail to compile, and so must the `g1_*` files (further
//! rejected forms), the `w1_*` files, the `q_*` files and the `r2_*` files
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

/// The rustc the `.stderr` files were recorded with. Another one words some of its messages
/// differently, so the files say nothing about it.
const RECORDED_WITH: &str = "rustc 1.100.";

/// Whether the active rustc is the one of [`RECORDED_WITH`]. `LOCO_UI_TESTS=1` asks for the
/// messages to be compared, so with another rustc it is an error.
fn recorded_with_this_rustc() -> bool {
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_string());
    let version = std::process::Command::new(rustc)
        .arg("--version")
        .output()
        .unwrap();
    let version = String::from_utf8_lossy(&version.stdout).trim().to_string();
    // `RUSTC_BOOTSTRAP` opens the nightly features, which macros use to mark longer spans.
    let nightly = std::env::var_os("RUSTC_BOOTSTRAP").is_some();
    let same = version.starts_with(RECORDED_WITH) && !nightly;
    let problem =
        format!(
        "the compiler messages in tests/ui are those of {RECORDED_WITH}x and this is {version}{}: \
         run them with `cargo +1.100 test`",
        if nightly { " with RUSTC_BOOTSTRAP set" } else { "" }
    );
    assert!(
        same || std::env::var("LOCO_UI_TESTS").as_deref() != Ok("1"),
        "{problem}"
    );
    if !same {
        eprintln!("skipped: {problem}");
    }
    same
}

#[test]
fn ui() {
    // A full check compiles the probes once per crate, in the SQLite run; its other runs
    // (sqlite-rev, perturb, postgres) set ORM_UI_SKIP=1 and take those results.
    if std::env::var_os("ORM_UI_SKIP").is_some_and(|v| v == "1") {
        return;
    }
    if !recorded_with_this_rustc() {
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
