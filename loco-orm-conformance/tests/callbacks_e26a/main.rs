//! Conformance tests, area `callbacks` (PLAN §4.5): rows that had no port, one test per
//! manifest row, named exactly after its id. See PORTING.md. A separate binary so the
//! existing `tests/callbacks` files stay as they are.
#![allow(
    non_snake_case,
    dead_code,
    unused_must_use,
    unused_imports,
    clippy::useless_conversion,
    clippy::await_holding_lock,
    clippy::type_complexity
)]

mod transaction_callbacks_e26a;
