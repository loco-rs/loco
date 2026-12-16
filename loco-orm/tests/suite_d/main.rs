//! loco-orm integration tests (st/w4, x1/xb). Each module below was its own test binary; it
//! keeps its own `scratch`/`common` copies, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]

mod grp_st_w4;
mod grp_x1_xb;
