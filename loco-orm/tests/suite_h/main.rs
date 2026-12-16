//! loco-orm integration tests (e3/filter, misc/3, 1 single-file binaries). Each module below was its own test binary; it
//! keeps its own `scratch`/`common` copies, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]

mod grp_e3_filter;
mod grp_misc_3;
mod rf_reflect_roundtrip;
