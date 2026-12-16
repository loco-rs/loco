//! loco-orm integration tests (correlated/d176). Each module below was its own test binary; it
//! keeps its own `scratch`/`common` copies, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]

mod grp_correlated_d176;
