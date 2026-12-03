//! `migration/columns_test.rb`.
//!
//! The migration helper's setup creates `test_models` (`Mig::test_models`); each
//! Rails `connection.<op>` is one applied step on the scratch database, and
//! `connection.columns` / `indexes` are raw catalog reads (`catalog.rs`).
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__columns__test_rename_column_preserves_default_value_not_null() {
    let mut m = Mig::new().await;
    m.test_models().await;
    // `add_column "test_models", "salary", :integer, default: 70000` (nullable).
    m.apply(|s| {
        s.add_column("test_models", "salary", |c| {
            c.integer().null().default(70_000);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    let before = m.catalog().column("test_models", "salary").await;
    check("L58", &before.and_then(|c| c.default));

    m.apply(|s| s.rename_column("test_models", "salary", "annual_salary"))
        .await
        .unwrap_or_else(|e| panic!("rename_column: {e}"));
    // `assert_includes TestModel.column_names, "annual_salary"`: Rails records the
    // collection; the port checks the column list it was taken from.
    let names = m.catalog().column_names("test_models").await;
    check("L62", &names);
    let after = m.catalog().column("test_models", "annual_salary").await;
    check("L64", &after.and_then(|c| c.default));
}

#[tokio::test]
async fn migration__columns__test_remove_column_with_index() {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "hat_name", |c| {
            c.string().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("add_column: {e}"));
    m.apply(|s| {
        s.add_index("test_models", "hat_name");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    check("L131", &m.catalog().indexes("test_models").await.len());
    // `remove_column` drops the column's index with it.
    m.apply(|s| s.remove_column("test_models", "hat_name"))
        .await
        .unwrap_or_else(|e| panic!("remove_column: {e}"));
    check("L133", &m.catalog().indexes("test_models").await.len());
}
