//! Rows D212 (unit UP) re-triaged from `compile-fail` to `port`: each stops at a known gap.
#![allow(non_snake_case)]

use loco_orm_conformance::oracle::{known_gap, Dialect};

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_with_no_selects_and_composite_primary_key_raises() {
    if gap("composite-keys") {
        return;
    }
    unreachable!("known gap: composite-keys");
}

#[tokio::test]
async fn finder__test_first_without_order_columns() {
    if gap("keyless-first-last-unordered") {
        return;
    }
    unreachable!("known gap: keyless-first-last-unordered");
}

#[tokio::test]
async fn finder__test_last_without_order_columns() {
    if gap("keyless-first-last-unordered") {
        return;
    }
    unreachable!("known gap: keyless-first-last-unordered");
}

#[tokio::test]
async fn finder__test_last_without_order_columns_and_raise_on_missing_required_finder_order_columns_disabled() {
    if gap("keyless-first-last-unordered") {
        return;
    }
    unreachable!("known gap: keyless-first-last-unordered");
}

// ---- real ports (D212) ---------------------------------------------------------------------------

use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::prelude::*;

/// The message of the `ArgumentError` Rails raised.
fn message<T>(result: &loco_orm::Result<T>) -> String {
    match result {
        Err(loco_orm::Error::Configuration(message)) => message.clone(),
        _ => String::new(),
    }
}

/// `Author.limit(10).select(:id).order(:name).and(Author.unscope(:order).limit(10).offset(10)
/// .select(:id).order(:id))`: the two differ in their order and offset, so `and` is refused
/// when the query runs (`select` is a type change, not a clause, so it is left out of both).
#[tokio::test]
async fn relation__and__test_and_with_structurally_incompatible_scope() {
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let result = Post::query()
        .limit(10)
        .order_by(Post::body.asc())
        .and(Post::query().limit(10).offset(10).order_by(Post::id.asc()))
        .all(&tx)
        .await;
    check_err("L33", &result);
    check("L37", &message(&result));
}
