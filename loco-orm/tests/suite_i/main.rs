//! loco-orm integration tests (aw/correlate, misc/4, 2 single-file binaries). Each module below was its own test binary; it
//! keeps its own `scratch`/`common` copies, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]

mod brief;
mod grp_aw_correlate;
mod grp_misc_4;
mod kpi15_proxy;
