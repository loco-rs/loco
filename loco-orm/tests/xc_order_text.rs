//! `reverse_order` of raw order text (Rails `reverse_sql_order`, D2216).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::sql::raw_expr;

#[model(table = "xc_ot_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub views: i32,
}

#[test]
fn the_direction_of_each_comma_part_is_swapped_or_appended() {
    let q = Post::query()
        .order_by(raw_expr::<String>("title, views DESC, id asc"))
        .reverse_order();
    assert!(
        q.to_sql(loco_orm::Dialect::Sqlite)
            .unwrap()
            .ends_with("ORDER BY title DESC, views ASC, id DESC"),
        "{}",
        q.to_sql(loco_orm::Dialect::Sqlite).unwrap()
    );
}

#[test]
fn a_function_of_several_arguments_cannot_be_reversed() {
    let q = Post::query()
        .order_by(raw_expr::<String>("concat(title, views)"))
        .reverse_order();
    assert!(q.to_sql(loco_orm::Dialect::Sqlite).is_err());
    let nulls = Post::query()
        .order_by(raw_expr::<String>("title NULLS FIRST"))
        .reverse_order();
    assert!(nulls.to_sql(loco_orm::Dialect::Sqlite).is_err());
}

#[test]
fn a_sorted_expression_only_flips_its_direction() {
    let q = Post::query()
        .order_by(raw_expr::<String>("REPLACE(title, '', '')").asc())
        .reverse_order();
    assert!(
        q.to_sql(loco_orm::Dialect::Sqlite)
            .unwrap()
            .ends_with("ORDER BY REPLACE(title, '', '') DESC"),
        "{}",
        q.to_sql(loco_orm::Dialect::Sqlite).unwrap()
    );
}
