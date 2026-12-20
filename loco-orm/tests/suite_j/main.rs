//! loco-orm integration tests (fixtures/ij, misc, 3 single-file binaries). Each module below was its own test binary; it
//! shares the one `scratch`/`common` declared below, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::items_after_statements,
    clippy::float_cmp,
    reason = "test code"
)]

#[path = "../w4_support/common.rs"]
mod common;
#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

mod be_sqlite_strict_default;
mod grp_fixtures_ij;
mod grp_misc;
mod kpi12_efault;
mod xf_default_timezone;
