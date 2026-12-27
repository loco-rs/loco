//! Rows D212 (unit UP) re-triaged from `compile-fail` to `port`: each stops at a known gap.
#![allow(non_snake_case)]

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_with_no_selects_and_composite_primary_key_raises(
) {
    use loco_orm_conformance::ar::cr::CrOrder;
    use loco_orm_conformance::oracle::unchecked;
    let cx = Cx::new(&["cpk_orders"]).await;
    let tx = cx.tx().await;
    // `cpk_groceries_order_1`: `Cpk::Order.where(id: subquery.select(:id))`. A subquery that
    // selects nothing (`where(id: subquery)`, Rails' ArgumentError "Cannot map composite primary
    // key [..] to id") does not compile: `in_query` takes a select of one column (probe
    // `ck_subquery_no_select`).
    let subquery = CrOrder::query()
        .filter_keys([(979_687_674, 885_633_525)])
        .select(CrOrder::id);
    let rows = CrOrder::query()
        .filter(CrOrder::id.in_query(subquery))
        .order(CrOrder::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L970", &rows);
    let why = "a subquery without a `select` does not compile (probe `ck_subquery_no_select`)";
    unchecked("L974", &["assert_raises"], why);
    unchecked("L978", &["assert_equal"], why);
}

// ---- real ports (D212) ---------------------------------------------------------------------------

use loco_orm_conformance::ar::assoc::Author;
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
/// when the query runs. The select comes after the `and`: `and` takes two queries, not two selects.
#[tokio::test]
async fn relation__and__test_and_with_structurally_incompatible_scope() {
    let cx = Cx::new(&["authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let posts_scope = Author::query()
        .unscope(loco_orm::Clause::Order)
        .limit(10)
        .offset(10)
        .order(Author::id);
    let result = Author::query()
        .limit(10)
        .order(Author::name)
        .and(posts_scope)
        .select(Author::id)
        .all()
        .on(&tx)
        .await;
    check_err("L33", &result);
    check("L37", &message(&result));
}
