//! `migration/references_foreign_key_test.rb`.
//!
//! The setup creates `testing_parents`. Rails' `t.references :x, foreign_key:
//! true` is loco-orm's `t.references("x_id", table)`, which always adds the
//! foreign key and an index. `connection.foreign_keys` is a raw catalog read.
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("testing_parents", |t| {
            t.id();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn migration__references_foreign_key__test_foreign_keys_can_be_created_with_the_table() {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("testing_parent_id", "testing_parents").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let fks = m.catalog().foreign_keys("testings").await;
    let fk = fks.first();
    check("L25", &fk.map(|f| f.from_table.clone()));
    check("L26", &fk.map(|f| f.to_table.clone()));
}

#[tokio::test]
async fn migration__references_foreign_key__test_multiple_foreign_keys_can_be_added_to_the_same_table(
) {
    let mut m = setup().await;
    m.apply(|s| {
        s.create_table("testings", |t| {
            t.id();
            t.references("parent1_id", "testing_parents").null();
            t.references("parent2_id", "testing_parents").null();
            t.references("self_join_id", "testings").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create_table: {e}"));
    let mut fks = m.catalog().foreign_keys("testings").await;
    fks.sort_by(|a, b| a.column.cmp(&b.column));
    let definitions: Vec<(String, String, String)> = fks
        .into_iter()
        .map(|f| (f.from_table, f.to_table, f.column))
        .collect();
    check("L272", &definitions);
}
