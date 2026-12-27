//! loco-orm integration tests (misc/10, misc/12, misc/2, misc/5, misc/9, xf/z1, 4 single-file binaries). Each module below was its own test binary; it
//! shares the one `scratch`/`common`/`faultproxy` declared below, and `tools/test_units.sh` runs each one as its own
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
#[path = "../faultproxy/mod.rs"]
mod faultproxy;
#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

mod be_fault_telemetry;
mod d145_driver;
mod grp_misc_10;
mod grp_misc_12;
mod grp_misc_2;
mod grp_misc_5;
mod grp_misc_9;
mod grp_xf_z1;
mod kpi15_faults2;
mod qr_pg_change_column;
