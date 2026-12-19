//! Compile-fail rows (D66.4): a Rails runtime error that rustc rejects in
//! loco-orm. One file per manifest row, `tests/ui/<area prefix>_<manifest id>.rs`;
//! the expected diagnostics (`.stderr`) are recorded by running with
//! `TRYBUILD=overwrite`, then reviewed, never written by hand.
//!
//! Probe prefixes are discovered from the directory; no list to edit.

#[test]
fn ui() {
    // D258: verify.sh compiles the probes once per crate, in the sqlite run; its other runs
    // (sqlite-rev, perturb, postgres) set ORM_UI_SKIP=1 and take those results.
    if std::env::var_os("ORM_UI_SKIP").is_some_and(|v| v == "1") {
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
