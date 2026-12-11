//! `adapters/postgresql/enum_test.rb`, the schema rows: `ActiveRecord::Schema.define` with an enum column, and
//! enums that live in more than one schema (D3054). Each statement names its schema: Rails' `with_test_schema`
//! puts the schema on the search path of its one connection, where this pool has several.
use loco_orm::migrate::{DumpOptions, DumpSchemas};
use loco_orm::raw;
use loco_orm_conformance::oracle::{check_match, check_passes, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn run(cx: &Cx, sql: &str) {
    raw::execute(sql)
        .run(cx.db())
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// `setup`: `create_enum("mood", ..)` and `postgresql_enums`.
async fn setup(cx: &Cx) {
    run(cx, "CREATE TYPE mood AS ENUM ('sad', 'ok', 'happy')").await;
    run(
        cx,
        "CREATE TABLE postgresql_enums (id bigserial PRIMARY KEY, current_mood mood)",
    )
    .await;
}

/// `dump_table_schema "postgresql_enums_in_test_schema"` over `test_schema` and `public`.
async fn dump_scoped(cx: &Cx, schemas: &[&str]) -> String {
    cx.db()
        .dump_schema(
            &DumpOptions::new()
                .only(&["postgresql_enums_in_test_schema"])
                .schemas(DumpSchemas::Named(
                    schemas.iter().map(|s| (*s).to_owned()).collect(),
                )),
        )
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_load() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    // `create_enum :color, [..]` and `change_table { t.enum :best_color, enum_type: "color", default: "blue", null: false }`
    run(&cx, "CREATE TYPE color AS ENUM ('blue', 'green')").await;
    run(
        &cx,
        "ALTER TABLE postgresql_enums ADD COLUMN best_color color NOT NULL DEFAULT 'blue'",
    )
    .await;
    let column = cx
        .db()
        .schema()
        .column("postgresql_enums", "best_color")
        .await
        .unwrap();
    let held = column.is_some_and(|c| {
        c.sql_type == "color"
            && !c.null
            && matches!(c.default, Some(loco_orm::migrate::reflect::DbDefault::Literal(ref d)) if d == "blue")
    });
    check_passes("L172", held);
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    run(&cx, "CREATE SCHEMA other_schema").await;
    run(
        &cx,
        "CREATE TYPE other_schema.mood_in_other_schema AS ENUM ('sad', 'ok', 'happy')",
    )
    .await;
    run(&cx, "CREATE SCHEMA test_schema").await;
    run(
        &cx,
        "CREATE TYPE test_schema.mood_in_test_schema AS ENUM ('sad', 'ok', 'happy')",
    )
    .await;
    run(
        &cx,
        "CREATE TABLE test_schema.postgresql_enums_in_test_schema (id bigserial PRIMARY KEY, \
         current_mood test_schema.mood_in_test_schema)",
    )
    .await;
    let out = dump_scoped(&cx, &["test_schema", "public"]).await;
    check_match(
        "L251",
        &out,
        r#"s\.create_enum\("public\.mood", \["sad", "ok", "happy"\]\)"#,
    );
    check_match(
        "L252",
        &out,
        r#"s\.create_enum\("test_schema\.mood_in_test_schema", \["sad", "ok", "happy"\]\)"#,
    );
    check_match(
        "L253",
        &out,
        r#"t\.enum_native\("current_mood", "test_schema\.mood_in_test_schema"\)"#,
    );
    // `assert_not_includes output, 'create_enum "other_schema.mood_in_other_schema"'`
    check_match(
        "L254",
        &out,
        r#"s\.create_enum\("other_schema\.mood_in_other_schema""#,
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_enums_with_same_name_in_different_schemas() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    run(&cx, "CREATE SCHEMA test_schema").await;
    run(
        &cx,
        "CREATE TYPE test_schema.mood AS ENUM ('angry', 'frustrated', 'content')",
    )
    .await;
    run(
        &cx,
        "CREATE TABLE test_schema.postgresql_enums_in_test_schema (id bigserial PRIMARY KEY, \
         current_mood test_schema.mood)",
    )
    .await;
    let out = dump_scoped(&cx, &["test_schema", "public"]).await;
    check_match(
        "L271",
        &out,
        r#"s\.create_enum\("public\.mood", \["sad", "ok", "happy"\]\)"#,
    );
    check_match(
        "L272",
        &out,
        r#"s\.create_enum\("test_schema\.mood", \["angry", "frustrated", "content"\]\)"#,
    );
    check_match(
        "L273",
        &out,
        r#"t\.enum_native\("current_mood", "test_schema\.mood"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_load_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    run(&cx, "CREATE SCHEMA test_schema").await;
    // `ActiveRecord::Schema.define { create_enum "mood_in_test_schema", ..; create_table ... t.enum "current_mood", .. }`
    run(
        &cx,
        "CREATE TYPE test_schema.mood_in_test_schema AS ENUM ('sad', 'ok', 'happy')",
    )
    .await;
    run(
        &cx,
        "CREATE TYPE public.mood AS ENUM ('sad', 'ok', 'happy')",
    )
    .await;
    run(
        &cx,
        "CREATE TABLE test_schema.postgresql_enums_in_test_schema (id bigserial PRIMARY KEY, \
         current_mood test_schema.mood_in_test_schema)",
    )
    .await;
    let column = cx
        .db()
        .schema()
        .column(
            "test_schema.postgresql_enums_in_test_schema",
            "current_mood",
        )
        .await
        .unwrap();
    // inside the schema (L289) the type reads `mood_in_test_schema`; from outside (L293) it is qualified
    let type_name = column.map(|c| c.sql_type).unwrap_or_default();
    check_passes("L289", type_name.ends_with("mood_in_test_schema"));
    check_passes("L293", type_name == "test_schema.mood_in_test_schema");
}
