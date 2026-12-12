//! `#[derive(HttpError)]` from `loco-macros`, behind the `macros` feature.
//!
//! The compile-fail `.stderr` snapshots depend on the exact rustc version, so
//! the trybuild half only runs when `LOCO_UI_TESTS=1` is set (as in
//! `tests/ui.rs`). Regenerate with
//! `LOCO_UI_TESTS=1 TRYBUILD=overwrite cargo test --features macros --test http_error_derive`.
#![cfg(feature = "macros")]

use axum::http::StatusCode;
use loco_rs::{prelude::*, Error};

#[derive(Debug, thiserror::Error, HttpError)]
enum OrderError {
    #[error("order {0} already shipped")]
    #[http(status = 409, code = "order_shipped")]
    Shipped(i32),
    #[error("no such coupon")]
    #[http(status = 404)]
    Coupon,
    #[error("ledger down: {reason}")]
    #[http(status = 502, code = "ledger_unavailable")]
    Ledger { reason: String },
    #[error("payment declined")]
    #[http(status = 500, expose = true)]
    Declined,
}

#[derive(Debug, thiserror::Error, HttpError)]
#[error("slow down")]
#[http(status = 429)]
struct RateLimited;

#[test]
fn enum_variants_map_status_code_and_description() {
    let e = OrderError::Shipped(7);
    assert_eq!(e.status(), StatusCode::CONFLICT);
    assert_eq!(e.code(), "order_shipped");
    assert_eq!(e.description().as_deref(), Some("order 7 already shipped"));

    let e = OrderError::Coupon;
    assert_eq!(e.status(), StatusCode::NOT_FOUND);
    assert_eq!(e.code(), "not_found");
    assert_eq!(e.description().as_deref(), Some("no such coupon"));

    let e = OrderError::Ledger {
        reason: "timeout".to_string(),
    };
    assert_eq!(e.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(e.code(), "ledger_unavailable");
    assert_eq!(e.description(), None);

    let e = OrderError::Declined;
    assert_eq!(e.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(e.code(), "internal_server_error");
    assert_eq!(e.description().as_deref(), Some("payment declined"));
}

#[test]
fn struct_derive() {
    assert_eq!(RateLimited.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(RateLimited.code(), "too_many_requests");
    assert_eq!(RateLimited.description().as_deref(), Some("slow down"));
}

#[test]
fn derived_errors_convert_with_question_mark() {
    // `loco_rs::Error` is the framework's public error type; its size is not ours to change.
    #[allow(clippy::result_large_err)]
    fn handler() -> loco_rs::Result<()> {
        fn check() -> std::result::Result<(), OrderError> {
            Err(OrderError::Shipped(1))
        }
        check()?;
        Ok(())
    }
    assert!(matches!(handler(), Err(Error::Http(_))));
}

#[test]
fn ui() {
    if std::env::var("LOCO_UI_TESTS").as_deref() != Ok("1") {
        eprintln!("skipping UI tests; set LOCO_UI_TESTS=1 to run them");
        return;
    }
    let t = trybuild::TestCases::new();
    t.pass("tests/ui_derive/pass_*.rs");
    t.compile_fail("tests/ui_derive/fail_*.rs");
}
