//! `adapters/postgresql/enum_test.rb`, the DDL rows (`pg-enum-ddl`): `drop_enum` and enum
//! types in a named schema.
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::reflect::Reflect;
use loco_orm::Dialect;
use loco_orm_conformance::mig::{self, Mig};
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

/// What `assert_nothing_raised { @connection.drop_enum .. }` returns: an empty `PG::Result`.
fn empty_result() -> Value {
    json!({ "__result": { "columns": [], "rows": [] } })
}

/// `test_schema` lives in the shared database: drop what an earlier run left (Rails'
/// `ensure drop_schema ..., if_exists: true`).
async fn clean(m: &Mig) {
    m.execute("DROP SCHEMA IF EXISTS test_schema CASCADE")
        .await
        .unwrap_or_else(|e| panic!("clean: {e}"));
}

#[tokio::test]
async fn adapters__postgresql__enum__test_drop_enum() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    // `@connection.create_enum :unused, []`
    m.apply(|s| s.create_enum("unused", Vec::<String>::new()))
        .await
        .unwrap_or_else(|e| panic!("create_enum: {e}"));
    let first = m
        .apply(|s| s.drop_enum("unused", Vec::<String>::new()))
        .await;
    check("L180", &mig::returned(first.is_ok(), empty_result()));
    let second = m
        .apply(|s| s.drop_enum_if_exists("unused", Vec::<String>::new()))
        .await;
    check("L184", &mig::returned(second.is_ok(), empty_result()));
    let third = m
        .apply(|s| s.drop_enum("unused", Vec::<String>::new()))
        .await;
    check_err("L188", &third);
}

#[tokio::test]
async fn adapters__postgresql__enum__test_enum_type_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
    let m = Mig::new().await;
    clean(&m).await;
    m.execute("CREATE SCHEMA test_schema").await.unwrap();
    // `with_test_schema("test_schema")`: a pool whose connections search that schema.
    let url = std::env::var("ORM_PG_URL").unwrap_or_default();
    let options = loco_orm::ConnectOptions::new(&url);
    let db = Db::connect_with(options.schema_search_path(&["test_schema"])).await;
    let db = db.unwrap_or_else(|e| panic!("connect: {e}"));
    let mood = mig::Step::new(|s| s.create_enum("mood_in_other_schema", ["sad", "ok", "happy"]));
    let table = mig::Step::new(|s| {
        s.create_table("postgresql_enums_in_other_schema", |t| {
            t.id();
            t.enum_native("current_mood", "mood_in_other_schema")
                .default("happy")
                .not_null();
        });
    });
    let steps = Migrations::new().add(1, "mood", mood);
    Migrator::new(&db, steps.clone()).up().await.unwrap();
    let made = Migrator::new(&db, steps.add(2, "table", table)).up().await;
    check_held("L211", &["assert_nothing_raised"], made.is_ok());
    let schema = db.schema();
    let there = schema
        .table_exists("postgresql_enums_in_other_schema")
        .await;
    check("L217", &there);
    clean(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__enum__test_enum_type_explicit_schema() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    clean(&m).await;
    m.apply(|s| {
        s.create_schema("test_schema");
        s.create_enum("test_schema.mood_in_other_schema", ["sad", "ok", "happy"]);
        s.create_table("test_schema.postgresql_enums_in_other_schema", |t| {
            t.id();
            t.enum_native("current_mood", "test_schema.mood_in_other_schema");
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create: {e}"));
    check(
        "L229",
        &m.db()
            .schema()
            .table_exists("test_schema.postgresql_enums_in_other_schema")
            .await,
    );
    let dropped = m
        .apply(|s| {
            s.drop_table("test_schema.postgresql_enums_in_other_schema");
            s.drop_enum("test_schema.mood_in_other_schema", ["sad", "ok", "happy"]);
        })
        .await;
    check("L231", &mig::returned(dropped.is_ok(), empty_result()));
    clean(&m).await;
}
