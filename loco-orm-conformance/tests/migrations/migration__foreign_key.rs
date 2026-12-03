//! `migration/foreign_key_test.rb`.
//!
//! The `ForeignKeyTest` setup creates `rockets` and `astronauts`; Rails'
//! `t.references :rocket` adds no foreign key by default, while loco-orm's
//! `references` always does, so the setup spells the column and index out.
//! `connection.foreign_keys` is a raw catalog read (`catalog.rs`).
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

async fn setup() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("rockets", |t| {
            t.id();
            t.string("name").null();
        });
        s.create_table("astronauts", |t| {
            t.id();
            t.string("name").null();
            t.big_integer("rocket_id").null().index();
            t.big_integer("favorite_rocket_id").null().index();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    m
}

#[tokio::test]
async fn migration__foreign_key__test_add_foreign_key_inferes_column() {
    let mut m = setup().await;
    // `add_foreign_key :astronauts, :rockets`: loco-orm takes the column and the
    // referenced key explicitly instead of inferring `rocket_id` / `id`.
    m.apply(|s| {
        s.add_foreign_key("astronauts", "rocket_id", "rockets", "id");
    })
    .await
    .unwrap_or_else(|e| panic!("add_foreign_key: {e}"));
    let fks = m.catalog().foreign_keys("astronauts").await;
    check("L213", &fks.len());
    let fk = fks.first();
    check("L216", &fk.map(|f| f.from_table.clone()));
    check("L217", &fk.map(|f| f.to_table.clone()));
    check("L218", &fk.map(|f| f.column.clone()));
    check("L219", &fk.map(|f| f.primary_key.clone()));
    // L220 (`fk.name`) is not asserted on SQLite, and Rails' `fk_rails_<hash>`
    // name is not loco-orm's `fk_<table>_<cols>` convention.
}
