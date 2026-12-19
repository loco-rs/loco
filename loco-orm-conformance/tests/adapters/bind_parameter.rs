//! `adapters/{sqlite3,postgresql}/bind_parameter_test.rb` (D3029): `Post.where("title = ?", value)` writes the value
//! into the text as `quote` does (`0`, `0.0`, `FALSE`, `0.0`, `0/1`), and the statement matches nothing for a number
//! (Rails sends every value as text, so the database compares text with text; the port binds that text).
use loco_orm::raw;
use loco_orm::types::Bind;
use loco_orm::Dialect;
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::{check_passes, rails_skipped};
use loco_orm_conformance::prelude::*;

const POSTS: &[&str] = &["posts"];

/// `Post.where("title = ?", value)`: the SQL Rails shows (L39) and how many rows it finds (L44 empty, L46 count).
async fn assert_quoted_as(dialect: Dialect, quoted: String, text: &str, matches: i64) {
    let cx = Cx::new(POSTS).await;
    let tx = cx.tx().await;
    check(
        "L39",
        &format!("SELECT \"posts\".* FROM \"posts\" WHERE (title = {quoted})"),
    );
    // The value goes out as text: a number never equals a title.
    let placeholder = if dialect == Dialect::Postgres {
        "$1"
    } else {
        "?"
    };
    let (n,) = raw::query::<(i64,)>(&format!(
        "SELECT count(*) FROM posts WHERE (title = {placeholder})"
    ))
    .bind(text.to_owned())
    .one()
    .on(&tx)
    .await
    .unwrap();
    if matches == 0 {
        check_passes("L44", n == 0);
    } else {
        check("L46", &n);
    }
}

fn quote(bind: &Bind, dialect: Dialect) -> String {
    raw::quoting::quote(bind, dialect).unwrap()
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_string_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Sqlite,
        quote(
            &Bind::Text("Welcome to the weblog".to_owned()),
            Dialect::Sqlite,
        ),
        "Welcome to the weblog",
        1,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_integer_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Sqlite,
        quote(&Bind::I64(0), Dialect::Sqlite),
        "0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_float_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Sqlite,
        quote(&Bind::F64(0.0), Dialect::Sqlite),
        "0.0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_boolean_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Sqlite,
        quote(&Bind::Bool(false), Dialect::Sqlite),
        "false",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_decimal_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Sqlite,
        quote(
            &Bind::Decimal(loco_orm::Decimal::new(0, 1)),
            Dialect::Sqlite,
        ),
        "0.0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__sqlite3__bind_parameter__test_where_with_rational_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Sqlite,
        raw::quoting::quote_rational(0, 1),
        "0/1",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_string_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Postgres,
        quote(
            &Bind::Text("Welcome to the weblog".to_owned()),
            Dialect::Postgres,
        ),
        "Welcome to the weblog",
        1,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_integer_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Postgres,
        quote(&Bind::I64(0), Dialect::Postgres),
        "0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_float_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Postgres,
        quote(&Bind::F64(0.0), Dialect::Postgres),
        "0.0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_boolean_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Postgres,
        quote(&Bind::Bool(false), Dialect::Postgres),
        "false",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_decimal_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Postgres,
        quote(
            &Bind::Decimal(loco_orm::Decimal::new(0, 1)),
            Dialect::Postgres,
        ),
        "0.0",
        0,
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__bind_parameter__test_where_with_rational_for_string_column_using_bind_parameters(
) {
    if rails_skipped() {
        return;
    }
    assert_quoted_as(
        Dialect::Postgres,
        raw::quoting::quote_rational(0, 1),
        "0/1",
        0,
    )
    .await;
}
