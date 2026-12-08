//! Unit Q3 (D162): rows whose Rails behaviour loco-orm cannot yet express. Each is a `known_gap`
//! with a GAPS-PP.md row; the KPIs count it as not passing.

use loco_orm_conformance::ar::kq::{KqBook, KqOrder};
use loco_orm_conformance::oracle::known_gap;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn relations__test_preloading_with_associations_default_scopes_and_merges() {
    if known_gap(OracleDialect::Sqlite, "preload-default-scope-merge")
        || known_gap(OracleDialect::Postgres, "preload-default-scope-merge")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_create_with_nested_attributes() {
    if known_gap(OracleDialect::Sqlite, "create-with-nested-attributes")
        || known_gap(OracleDialect::Postgres, "create-with-nested-attributes")
    {
        return;
    }
}

#[tokio::test]
async fn relations__test_find_or_initialize_by_with_cpk_association() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `order1 = Cpk::Order.create!(id: [1, 1])`, `order2 = Cpk::Order.create!(id: [1, 2])`.
    let order1 = KqOrder::new()
        .shop_id(Some(1))
        .id(1)
        .create(&tx)
        .await
        .unwrap();
    let order2 = KqOrder::new()
        .shop_id(Some(1))
        .id(2)
        .create(&tx)
        .await
        .unwrap();
    // `Cpk::Book.create!(id: [2, 1], order: order1)`.
    order1
        .assoc(KqOrder::books)
        .create(KqBook::new().author_id(2).id(1), &tx)
        .await
        .unwrap();
    // `Cpk::Book.find_or_initialize_by(order: order2)`: no book of order2, so one is built from the
    // order's composite key; `book.order` reads it back through `(shop_id, order_id)`.
    let by_order = || order2.related(KqOrder::books);
    let found = by_order().first(&tx).await.unwrap();
    assert!(found.is_none(), "order2 has no book");
    let book = by_order().build(KqBook::new());
    let loaded = KqOrder::find(
        (
            book.get(KqBook::shop_id),
            book.get(KqBook::order_id).unwrap(),
        ),
        &tx,
    )
    .await;
    check("L1743", &loaded);
}
