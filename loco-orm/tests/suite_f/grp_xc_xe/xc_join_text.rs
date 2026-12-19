//! Joins and `FROM` written as SQL text (Rails `joins("LEFT JOIN ..")`, `from("(..) alias")`, D2220).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;

#[model(table_name = "xc_jt_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[test]
fn join_text_follows_the_from_table_and_blank_text_adds_nothing() {
    let q = Post::query()
        .joins_sql("INNER JOIN xc_jt_c ON xc_jt_c.post_id = xc_jt_posts.id")
        .joins_sql("  ")
        .joins_sql(", extra");
    let sql = q.to_sql(loco_orm::Dialect::Sqlite).unwrap();
    assert!(
        sql.ends_with(
            "FROM \"xc_jt_posts\" INNER JOIN xc_jt_c ON xc_jt_c.post_id = xc_jt_posts.id , extra"
        ),
        "{sql}"
    );
}

#[test]
fn from_text_takes_program_built_text() {
    let inner = Post::query().to_sql(loco_orm::Dialect::Sqlite).unwrap();
    let sql = Post::query()
        .from_text(format!("({inner}) t"))
        .to_sql(loco_orm::Dialect::Sqlite)
        .unwrap();
    assert!(sql.contains("FROM (SELECT"), "{sql}");
}

#[test]
fn last_of_an_irreversible_text_order_names_the_text() {
    let q = Post::query().order(loco_orm::sql::raw_expr::<String>("coalesce(a, b)"));
    let err = q
        .reverse_order()
        .to_sql(loco_orm::Dialect::Sqlite)
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Order \"coalesce(a, b)\" cannot be reversed automatically"
    );
}
