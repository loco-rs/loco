//! `adapters/postgresql/enum_test.rb`, the DDL rows (`pg-enum-ddl`): `drop_enum` and enum
//! types in a named schema.
use loco_orm::Dialect;
use loco_orm_conformance::mig::{self, Mig};
use loco_orm_conformance::oracle::rails_skipped;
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
    check(
        "L180",
        &mig::returned(first.is_ok(), empty_result()),
    );
    let second = m
        .apply(|s| s.drop_enum_if_exists("unused", Vec::<String>::new()))
        .await;
    check(
        "L184",
        &mig::returned(second.is_ok(), empty_result()),
    );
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
    let mut m = Mig::new().await;
    clean(&m).await;
    // `with_test_schema("test_schema")` makes the schema the search path. The runner keeps
    // `schema_migrations` on the scratch schema, so the objects are named by schema instead.
    m.apply(|s| {
        s.create_schema("test_schema");
        s.create_enum("test_schema.mood_in_other_schema", ["sad", "ok", "happy"]);
    })
    .await
    .unwrap_or_else(|e| panic!("schema: {e}"));
    let made = m
        .apply(|s| {
            s.create_table("test_schema.postgresql_enums_in_other_schema", |t| {
                t.id();
                t.enum_native("current_mood", "test_schema.mood_in_other_schema")
                    .default("happy")
                    .not_null();
            })
        })
        .await;
    check(
        "L211",
        &mig::returned(made.is_ok(), json!({ "__opaque": "PG::Result" })),
    );
    check(
        "L217",
        &m.catalog()
            .table_exists("test_schema.postgresql_enums_in_other_schema")
            .await,
    );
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
        &m.catalog()
            .table_exists("test_schema.postgresql_enums_in_other_schema")
            .await,
    );
    let dropped = m
        .apply(|s| {
            s.drop_table("test_schema.postgresql_enums_in_other_schema");
            s.drop_enum("test_schema.mood_in_other_schema", ["sad", "ok", "happy"]);
        })
        .await;
    check(
        "L231",
        &mig::returned(dropped.is_ok(), empty_result()),
    );
    clean(&m).await;
}
