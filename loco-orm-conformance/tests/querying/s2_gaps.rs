//! Unit S2 (D120): reflection rows with no loco-orm counterpart, recorded as `known_gap`
//! (rows in `research/orm-eval/state/GAPS-PP.md`).
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn column_alias__test_column_alias() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    // `Topic.lease_connection.select_all("SELECT id AS pk FROM topics").columns`.
    let columns = loco_orm::raw::query::<(i64,)>("SELECT id AS pk FROM topics")
        .columns(&tx)
        .await;
    check("L11", &columns);
}

#[tokio::test]
async fn scoping__named_scoping__test_scoped_are_lazy_loaded_if_table_still_does_not_exist() {
    if rails_skipped() {
        return;
    }
    if known_gap(Dialect::Sqlite, "lazy-schema-load") {
        return;
    }
    if known_gap(Dialect::Postgres, "lazy-schema-load") {
        return;
    }
}
