//! Compile-fail rows (D66.4): a Rails runtime error that rustc rejects in
//! loco-orm. One file per manifest row, `tests/ui/<area prefix>_<manifest id>.rs`;
//! the expected diagnostics (`.stderr`) are recorded by running with
//! `TRYBUILD=overwrite`, then reviewed, never written by hand.
//!
//! Areas append their prefix to the list below.

#[test]
#[allow(clippy::single_element_loop)] // other areas append their prefix
fn ui() {
    // D258: verify.sh compiles the probes once per crate, in the sqlite run; its other runs
    // (sqlite-rev, perturb, postgres) set ORM_UI_SKIP=1 and take those results.
    if std::env::var_os("ORM_UI_SKIP").is_some_and(|v| v == "1") {
        return;
    }
    let cases = trybuild::TestCases::new();
    for prefix in [
        "mig",
        "arel",
        "associations",
        "relation",
        "callbacks",
        "persistence",
        "transactions",
        "transaction_isolation",
        "scoping",
        "validations",
        "misc",
        "serialization",
    ] {
        cases.compile_fail(format!("tests/ui/{prefix}_*.rs"));
    }
}
