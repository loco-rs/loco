//! `migration/rename_table_test.rb`.
//!
//! Setup: the migration helper's `test_models`, plus `url`, minus the timestamps
//! (`rename_table_test.rb:12`).
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn migration__rename_table__test_rename_table_does_not_rename_custom_named_index() {
    let mut m = Mig::new().await;
    m.test_models().await;
    m.apply(|s| {
        s.add_column("test_models", "url", |c| {
            c.string().null();
        });
        s.remove_column("test_models", "created_at");
        s.remove_column("test_models", "updated_at");
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m.apply(|s| {
        s.add_index("test_models", "url").name("special_url_idx");
    })
    .await
    .unwrap_or_else(|e| panic!("add_index: {e}"));
    m.apply(|s| s.rename_table("test_models", "octopi"))
        .await
        .unwrap_or_else(|e| panic!("rename_table: {e}"));
    let names: Vec<String> = m
        .catalog()
        .indexes("octopi")
        .await
        .into_iter()
        .map(|i| i.name)
        .collect();
    check("L97", &names);
}
