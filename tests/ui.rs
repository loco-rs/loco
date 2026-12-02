//! Compile-fail tests for the `#[diagnostic::on_unimplemented]` messages on
//! Loco's public traits.
//!
//! The `.stderr` snapshots depend on the exact rustc version, so these only
//! run when `LOCO_UI_TESTS=1` is set. Regenerate snapshots with
//! `LOCO_UI_TESTS=1 TRYBUILD=overwrite cargo test --test ui`.

#[test]
fn ui() {
    if std::env::var("LOCO_UI_TESTS").as_deref() != Ok("1") {
        eprintln!("skipping UI tests; set LOCO_UI_TESTS=1 to run them");
        return;
    }
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}
