//! Compile-fail rows (D66.4): a Rails runtime error that rustc rejects in
//! loco-orm. One file per manifest row, `tests/ui/<area prefix>_<manifest id>.rs`;
//! the expected diagnostics (`.stderr`) are recorded by running with
//! `TRYBUILD=overwrite`, then reviewed, never written by hand.
//!
//! Areas append their prefix to the list below.

#[test]
#[allow(clippy::single_element_loop)] // other areas append their prefix
fn ui() {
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
