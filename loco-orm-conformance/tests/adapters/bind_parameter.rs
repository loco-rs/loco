//! `adapters/{sqlite3,postgresql}/bind_parameter_test.rb` (D3029): `Post.where("title = ?", value)` over a text column.
use loco_orm::raw;

use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{known_gap, rails_skipped, Dialect};
use loco_orm_conformance::prelude::*;

const POSTS: &[&str] = &["posts"];

/// `Post.where("title = ?", value)`: its `to_sql` with the value as `quote` writes it (L39), and the rows it finds with
/// the value bound (L44 none, L46 how many).
async fn assert_quoted_as(value: impl loco_orm::types::SqlType, matches: i64) {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let quoted = raw::quoting::quote(&value.to_bind(), tx.dialect()).unwrap();
    let relation = Post::filter(raw::condition("title = ?").bind_sql(quoted));
    check("L39", &relation.to_sql_inline(tx.dialect()).unwrap());
    let relation = Post::filter(raw::condition("title = ?").bind(value));
    if matches == 0 {
        check("L44", &relation.all().on(&tx).await.unwrap());
    } else {
        let (n, sql) = capture(relation.count().on(&tx)).await;
        check("L46", &n.unwrap());
        check_sql("L46", &sql);
    }
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_string_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as("Welcome to the weblog".to_owned(), 1).await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_integer_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(0_i64, 0).await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_float_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(0.0_f64, 0).await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_boolean_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(false, 0).await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_decimal_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(loco_orm::Decimal::new(0, 1), 0).await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_rational_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    // No Rust type is Ruby's `Rational`: `quote_rational` writes its text, and Rails sends it as a float.
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let text = raw::quoting::quote_rational(0, 1);
    let relation = Post::filter(raw::condition("title = ?").bind_sql(text));
    check("L39", &relation.to_sql_inline(tx.dialect()).unwrap());
    let relation = Post::filter(raw::condition("title = ?").bind(0.0_f64));
    check("L44", &relation.all().on(&tx).await.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_string_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as("Welcome to the weblog".to_owned(), 1).await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_integer_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Postgres, "raw-bind-as-text") {
        return;
    }
    assert_quoted_as(0_i64, 0).await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_float_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Postgres, "raw-bind-as-text") {
        return;
    }
    assert_quoted_as(0.0_f64, 0).await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_boolean_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Postgres, "raw-bind-as-text") {
        return;
    }
    assert_quoted_as(false, 0).await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_decimal_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Postgres, "raw-bind-as-text") {
        return;
    }
    assert_quoted_as(loco_orm::Decimal::new(0, 1), 0).await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_rational_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Postgres, "raw-bind-as-text") {
        return;
    }
    // No Rust type is Ruby's `Rational`: `quote_rational` writes its text, and Rails sends it as a float.
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    let text = raw::quoting::quote_rational(0, 1);
    let relation = Post::filter(raw::condition("title = ?").bind_sql(text));
    check("L39", &relation.to_sql_inline(tx.dialect()).unwrap());
    let relation = Post::filter(raw::condition("title = ?").bind(0.0_f64));
    check("L44", &relation.all().on(&tx).await.unwrap());
}
