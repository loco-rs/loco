//! Conformance ports of Rails' `test/cases/encryption/**` (D2119, unit XB): the rows XM built in
//! `loco-orm/tests/enc_rows_*.rs`, checked against Rails' recorded assertions (oracle traces).
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "a test is named after its Rails test, and a port keeps the statements of that test"
)]
#![allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::items_after_statements,
    clippy::float_cmp,
    reason = "test code"
)]

mod api;
mod cipher;
mod common;
mod contexts;
mod fixtures;
mod frozen;
mod keys;
mod leftovers;
mod misc;
mod models;
mod providers;
mod queries;
mod record;
mod schemes;
mod serializers;
mod uniqueness;
mod xg_configurable;
mod xq_cipher_inspect;
