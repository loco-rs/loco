//! `unsafe_raw_sql_test.rb` (unit HY, D242): the rows that pass typed columns where Rails passes
//! symbols. The string and `Arel.sql` rows are `na(R03)` and the "disallows" rows are compile-fail
//! probes. A direction is `.asc()` / `.desc()`; the spellings Rails coerces (`:ASC`, `"asc"`) are
//! that same call, or the text of a raw expression.

use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["posts", "comments"];

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_symbol_column_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(:title).pluck(:id)`.
    let ids = Post::query()
        .order(Post::title)
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L23", &ids);
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_downcase_symbol_direction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(title: :asc).pluck(:id)`.
    let ids = Post::query()
        .order(Post::title.asc())
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L31", &ids);
}

/// `Post.order(title: direction).pluck(:id)`: a direction that arrives as text picks the typed
/// order, or is written out as SQL. Rails compares one with the other; so does the last line, and
/// the ids it keeps are the recorded ones.
async fn order_with_direction(key: &str, direction: &str) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let column = if direction.eq_ignore_ascii_case("asc") {
        Post::title.asc()
    } else {
        Post::title.desc()
    };
    let typed = Post::query().order(column).select(Post::id).all().on(&tx);
    let typed = typed.await.unwrap();
    let text = raw_expr::<String>(&format!("title {direction}"));
    let raw = Post::query().order(text).select(Post::id).all().on(&tx);
    let raw = raw.await.unwrap();
    check(key, &(typed == raw).then_some(typed));
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_upcase_symbol_direction() {
    order_with_direction("L39", "ASC").await;
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_string_direction() {
    order_with_direction("L47", "asc").await;
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_multiple_columns() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(:author_id, :title).pluck(:id)`.
    let ids = Post::query()
        .order((Post::author_id, Post::title))
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L55", &ids);
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_allows_mixed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(:author_id, title: :asc).pluck(:id)`.
    let ids = Post::query()
        .order(Post::author_id)
        .order(Post::title.asc())
        .select(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L63", &ids);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_allows_symbol_column_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.pluck(:title)`, in primary key order.
    let titles = Post::query()
        .order(Post::id.asc())
        .select(Post::title)
        .all()
        .on(&tx)
        .await;
    check("L220", &titles);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_allows_multiple_column_names() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.pluck(:title, :id)`.
    let values = Post::query()
        .order(Post::id.asc())
        .select((Post::title, Post::id))
        .all()
        .on(&tx)
        .await;
    check("L228", &values);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_allows_column_names_with_includes() {
    if known_gap(OracleDialect::Sqlite, "includes-select-not-joined")
        || known_gap(OracleDialect::Postgres, "includes-select-not-joined")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.includes(:comments).pluck(:title, :id)` reads the `LEFT OUTER JOIN`: one value per
    // comment, so a post with two comments appears twice.
    let values = Post::query()
        .includes(Post::comments)
        .order(Post::id.asc())
        .select((Post::title, Post::id))
        .all()
        .on(&tx)
        .await;
    // The statement has no order the test names; Rails' own two reads agree, the recorded list is
    // in the database's join order.
    check_unordered("L236", &values);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_allows_auto_generated_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.pluck(:tags_count)`: a column no `attribute` line declares.
    let counts = Post::query()
        .order(Post::id.asc())
        .select(Post::tags_count)
        .all()
        .on(&tx)
        .await;
    check("L244", &counts);
}

#[tokio::test]
async fn unsafe_raw_sql__test_order_always_allows_arel() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(Arel.sql("length(title)")).pluck(:title)`.
    let titles = Post::query()
        .order(raw_expr::<i64>("length(title)"))
        .select(Post::title)
        .all()
        .on(&tx)
        .await;
    check_unordered("L137", &titles);
}

#[tokio::test]
async fn unsafe_raw_sql__test_pluck_always_allows_arel() {
    if known_gap(OracleDialect::Sqlite, "includes-select-not-joined")
        || known_gap(OracleDialect::Postgres, "includes-select-not-joined")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.includes(:comments).pluck(:title, Arel.sql("length(title)"))`.
    let values = Post::query()
        .includes(Post::comments)
        .order(Post::id.asc())
        .select((Post::title, raw_expr::<i64>("length(title)")))
        .all()
        .on(&tx)
        .await;
    check_unordered("L293", &values);
}
