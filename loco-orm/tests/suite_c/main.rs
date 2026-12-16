//! loco-orm integration tests (m2/q5, 1 single-file binaries). Each module below was its own test binary; it
//! keeps its own `scratch`/`common` copies, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]

mod enc_rows_queries;
mod grp_m2_q5;
