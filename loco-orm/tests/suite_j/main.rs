//! loco-orm integration tests (fixtures/ij, misc, 3 single-file binaries). Each module below was its own test binary; it
//! keeps its own `scratch`/`common` copies, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]

mod be_sqlite_strict_default;
mod grp_fixtures_ij;
mod grp_misc;
mod kpi12_efault;
mod xf_default_timezone;
