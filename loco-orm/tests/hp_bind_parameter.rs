//! Rails `adapters/{postgresql,sqlite3}/bind_parameter_test.rb` (D1173, D1174): a value spliced
//! into `title = ?` is quoted by its type and the statement runs. One function per manifest id;
//! no oracle trace exists, so no row is flipped (D960).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::raw::{self, quoting};
use loco_orm::types::Bind;
use loco_orm::{Db, Decimal, Dialect};

#[path = "w4_support/common.rs"]
mod common;

async fn posts(db: &Db) {
    raw::execute("CREATE TABLE posts (id integer PRIMARY KEY, title varchar(255))")
        .run(db)
        .await
        .unwrap();
    raw::execute("INSERT INTO posts (id, title) VALUES (1, 'Welcome to the weblog'), (2, 'So I was thinking')")
        .run(db).await.unwrap();
}

/// `Post.where("title = ?", value)`: `quoted` stands for the value; the statement is what
/// Rails' `relation.to_sql` shows. PostgreSQL has no `varchar = integer` operator, so a
/// non-text literal is only required to be accepted by SQLite.
async fn check(db: &Db, dialect: Dialect, quoted: &str, expected: &str, matches: i64) {
    assert_eq!(quoted, expected);
    let sql = format!("SELECT count(*) FROM posts WHERE (title = {quoted})");
    match raw::query::<(i64,)>(&sql).one(db).await {
        Ok(r) => assert_eq!(r.0, matches),
        Err(e) => assert!(dialect == Dialect::Postgres && matches == 0, "{e}"),
    }
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_string_for_string_column_using_bind_parameters(
) {
    let Some(db) = common::pg("hp_bp_string").await else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Postgres,
        &quoting::quote(
            &Bind::Text("Welcome to the weblog".into()),
            Dialect::Postgres,
        )
        .unwrap(),
        "'Welcome to the weblog'",
        1,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_integer_for_string_column_using_bind_parameters(
) {
    let Some(db) = common::pg("hp_bp_integer").await else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Postgres,
        &quoting::quote(&Bind::I64(0), Dialect::Postgres).unwrap(),
        "0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_float_for_string_column_using_bind_parameters(
) {
    let Some(db) = common::pg("hp_bp_float").await else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Postgres,
        &quoting::quote(&Bind::F64(0.0), Dialect::Postgres).unwrap(),
        "0.0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_boolean_for_string_column_using_bind_parameters(
) {
    let Some(db) = common::pg("hp_bp_boolean").await else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Postgres,
        &quoting::quote(&Bind::Bool(false), Dialect::Postgres).unwrap(),
        "FALSE",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_decimal_for_string_column_using_bind_parameters(
) {
    let Some(db) = common::pg("hp_bp_decimal").await else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Postgres,
        &quoting::quote(&Bind::Decimal(Decimal::new(0, 1)), Dialect::Postgres).unwrap(),
        "0.0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_rational_for_string_column_using_bind_parameters(
) {
    let Some(db) = common::pg("hp_bp_rational").await else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Postgres,
        &quoting::quote_rational(0, 1),
        "0/1",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_string_for_string_column_using_bind_parameters(
) {
    let Some(db) = Some(common::sqlite().await) else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Sqlite,
        &quoting::quote(&Bind::Text("Welcome to the weblog".into()), Dialect::Sqlite).unwrap(),
        "'Welcome to the weblog'",
        1,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_integer_for_string_column_using_bind_parameters(
) {
    let Some(db) = Some(common::sqlite().await) else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Sqlite,
        &quoting::quote(&Bind::I64(0), Dialect::Sqlite).unwrap(),
        "0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_float_for_string_column_using_bind_parameters(
) {
    let Some(db) = Some(common::sqlite().await) else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Sqlite,
        &quoting::quote(&Bind::F64(0.0), Dialect::Sqlite).unwrap(),
        "0.0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_boolean_for_string_column_using_bind_parameters(
) {
    let Some(db) = Some(common::sqlite().await) else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Sqlite,
        &quoting::quote(&Bind::Bool(false), Dialect::Sqlite).unwrap(),
        "FALSE",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_decimal_for_string_column_using_bind_parameters(
) {
    let Some(db) = Some(common::sqlite().await) else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Sqlite,
        &quoting::quote(&Bind::Decimal(Decimal::new(0, 1)), Dialect::Sqlite).unwrap(),
        "0.0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_rational_for_string_column_using_bind_parameters(
) {
    let Some(db) = Some(common::sqlite().await) else {
        return;
    };
    posts(&db).await;
    check(
        &db,
        Dialect::Sqlite,
        &quoting::quote_rational(0, 1),
        "0/1",
        0,
    )
    .await;
}
