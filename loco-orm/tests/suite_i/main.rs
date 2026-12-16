//! loco-orm integration tests (aw/correlate, misc/4, 2 single-file binaries). Each module below was its own test binary; it
//! shares the one `scratch`/`common` declared below, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]

#[path = "../w4_support/common.rs"]
mod common;
#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

mod brief;
mod grp_aw_correlate;
mod grp_misc_4;
mod kpi15_proxy;
