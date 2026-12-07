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
    let cases = trybuild::TestCases::new();
    for probe in [
        "p1", "p2", "p3", "p4", "p5", "p6", "p7", "replica", "g1", "w1", "w4", "q", "q2", "r2",
<<<<<<< HEAD
        "a3", "w2a", "a4", "w2b", "w2c", "b7p", "b7w", "b7m", "e3", "d187", "d191", "ab", "ht", "hb",
=======
        "a3", "w2a", "a4", "w2b", "w2c", "b7p", "b7w", "b7m", "e3", "d187", "d191", "ab", "ht", "pl",
>>>>>>> ab3b22adacfd514140d5d9372ecdee5d59936c79
    ] {
        cases.compile_fail(format!("tests/ui/{probe}_*.rs"));
    }
    cases.pass("tests/ui/ok_*.rs");
}
