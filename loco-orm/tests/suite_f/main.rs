//! loco-orm integration tests (d1838/dy, xc/xe). Each module below was its own test binary; it
//! keeps its own `scratch`/`common` copies, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]

mod grp_d1838_dy;
mod grp_xc_xe;
