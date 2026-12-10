//! D1838: raw conditions take named and list binds and `sanitized` is Rails' `sanitize_sql_array`
//! (values from `ActiveRecord::Base.sanitize_sql_array` in Rails 8.1.4.1; the corpus app `sanitize`
//! compares the rest on both dialects).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::Dialect;
use loco_orm::raw;

#[test]
fn sanitized_matches_sanitize_sql_array() {
    let d = Dialect::Postgres;
    let s = |c: raw::RawCond| c.sanitized(d).unwrap();
    assert_eq!(
        s(raw::condition("a = ? AND b = ?")
            .bind("x'y".to_owned())
            .bind(1_i32)),
        "a = 'x''y' AND b = 1"
    );
    assert_eq!(
        s(raw::condition("id IN (?)").bind_list([1_i32, 2])),
        "id IN (1,2)"
    );
    assert_eq!(
        s(raw::condition("id IN (?)").bind_list(Vec::<i32>::new())),
        "id IN (NULL)"
    );
    assert_eq!(s(raw::condition("a = :a").bind_named_null("a")), "a = NULL");
    assert_eq!(
        s(raw::condition("a::text = :a OR b = :a").bind_named("a", "v".to_owned())),
        "a::text = 'v' OR b = 'v'"
    );
    assert_eq!(s(raw::condition("?").bind(true)), "TRUE");
    assert_eq!(s(raw::condition("?").bind(false)), "FALSE");
    assert_eq!(
        s(raw::condition("?").bind(rust_decimal::Decimal::new(1250, 2))),
        "12.5"
    );
    assert!(raw::condition("a = ? AND b = ?")
        .bind(1_i32)
        .sanitized(d)
        .is_err());
}
