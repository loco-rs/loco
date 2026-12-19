//! `quoting_test#test_quote_bit_string`, `schema_test#test_raise_wrapped_exception_on_bad_prepare` (ST, D1419).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::BitString;
use loco_orm::prelude::*;
use loco_orm::raw;

#[test]
fn hostile_bit_string_is_refused_before_any_sql() {
    let value = "'); SELECT * FROM users; /*\n01\n*/--";
    assert!(value.parse::<BitString>().is_err());
    assert!("0101".parse::<BitString>().is_ok());
    assert!("xF".parse::<BitString>().is_ok());
    assert!("0102".parse::<BitString>().is_err());
}

#[tokio::test]
async fn bad_placeholder_is_a_wrapped_database_error() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skip: ORM_PG_URL not set");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    // A raw `?` is not a PostgreSQL placeholder (`$1` is); the server's refusal comes back as
    // `Error::Database`, not a panic.
    let err = raw::query::<(i64,)>("select 1 where 1 = ?")
        .bind(1_i64)
        .all()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, loco_orm::Error::Database(_)), "{err:?}");
}
