//! Compile-fail rows (D66.4): a Rails runtime error that rustc rejects in
//! loco-orm. One file per manifest row, `tests/ui/<area prefix>_<manifest id>.rs`;
//! the expected diagnostics (`.stderr`) are recorded by running with
//! `TRYBUILD=overwrite`, then reviewed, never written by hand.
//!
//! Probe prefixes are discovered from the directory; no list to edit.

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
    match std::env::var("LOCO_UI_TESTS").as_deref() {
        _ if same => {}
        Ok("1") => panic!("{problem}"),
        _ => eprintln!("skipped: {problem}"),
    }
    same
}

#[test]
fn ui() {
    // D258: a full check compiles the probes once per crate, in the sqlite run; its other runs
    // (sqlite-rev, perturb, postgres) set ORM_UI_SKIP=1 and take those results.
    if std::env::var_os("ORM_UI_SKIP").is_some_and(|v| v == "1") {
        return;
    }
    if !recorded_with_this_rustc() {
        return;
    }
    let cases = trybuild::TestCases::new();
    // Discovered, not listed: every `tests/ui/<prefix>_*.rs` is a compile-fail group.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ui");
    let mut prefixes: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            let stem = name.strip_suffix(".rs")?;
            Some(stem.split('_').next().unwrap().to_owned())
        })
        .collect();
    prefixes.sort();
    prefixes.dedup();
    // `ORM_UI_ONLY=<prefix>` compiles one group (to record a new probe's `.stderr`).
    if let Ok(only) = std::env::var("ORM_UI_ONLY") {
        // A full probe name (or any longer file prefix) narrows to those files.
        if only.contains('_') {
            cases.compile_fail(format!("tests/ui/{only}*.rs"));
            prefixes.clear();
        } else {
            prefixes.retain(|p| *p == only);
        }
    }
    for prefix in &prefixes {
        cases.compile_fail(format!("tests/ui/{prefix}_*.rs"));
    }
}
