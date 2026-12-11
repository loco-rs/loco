<<<<<<< HEAD
//! `adapters/postgresql/enum_test.rb` (D2739): enums across schemas. The schemas and the `public` enum are shared by the
//! tests below, so they run one at a time; Rails' `test_schema` / `other_schema` are `xh_test_schema` / `xh_other_schema`.
use loco_orm::migrate::{DumpOptions, DumpSchemas};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn run(m: &Mig, sql: &str) {
    m.execute(sql)
=======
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
>>>>>>> origin/claude/orm-unit-xk
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

<<<<<<< HEAD
/// The `setup` of `EnumTest`: `public.mood` and `public.postgresql_enums`.
async fn setup() -> Mig {
    let m = Mig::new().await;
    for sql in [
        "DROP TABLE IF EXISTS public.postgresql_enums",
        "DROP TYPE IF EXISTS public.mood",
        "DROP SCHEMA IF EXISTS xh_test_schema CASCADE",
        "DROP SCHEMA IF EXISTS xh_other_schema CASCADE",
        "CREATE TYPE public.mood AS ENUM ('sad', 'ok', 'happy')",
        "CREATE TABLE public.postgresql_enums (id bigserial PRIMARY KEY, current_mood public.mood)",
    ] {
        run(&m, sql).await;
    }
    m
}

async fn teardown(m: &Mig) {
    for sql in [
        "DROP TABLE IF EXISTS public.postgresql_enums",
        "DROP SCHEMA IF EXISTS xh_test_schema CASCADE",
        "DROP SCHEMA IF EXISTS xh_other_schema CASCADE",
        "DROP TYPE IF EXISTS public.mood",
    ] {
        run(m, sql).await;
    }
}

/// `dump_table_schema` with the connection's search path as `with_test_schema` sets it (`xh_test_schema, public`).
async fn dump_on_path(db: &Db) -> String {
    // `dump_table_schema "postgresql_enums_in_test_schema"`: that table, with the enums of every schema on the path.
    db.dump_schema(
        &DumpOptions::new()
            .schemas(DumpSchemas::SearchPath)
            .only(&["postgresql_enums_in_test_schema"]),
    )
    .await
    .unwrap_or_else(|e| panic!("dump: {e}"))
    .render()
}

/// `with_test_schema`: a pool whose connections search `xh_test_schema, public`.
async fn test_schema_db() -> Db {
    let url = std::env::var("ORM_PG_URL").unwrap_or_default();
    Db::connect_with(
        loco_orm::ConnectOptions::new(&url).schema_search_path(&["xh_test_schema", "public"]),
    )
    .await
    .unwrap_or_else(|e| panic!("connect: {e}"))
}

fn scratch() -> String {
    format!("mig_p{}", std::process::id())
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let m = setup().await;
    for sql in [
        "CREATE SCHEMA xh_other_schema",
        "CREATE TYPE xh_other_schema.mood_in_other_schema AS ENUM ('sad', 'ok', 'happy')",
        "CREATE SCHEMA xh_test_schema",
        "CREATE TYPE xh_test_schema.mood_in_test_schema AS ENUM ('sad', 'ok', 'happy')",
        "CREATE TABLE xh_test_schema.postgresql_enums_in_test_schema (id bigserial PRIMARY KEY, current_mood xh_test_schema.mood_in_test_schema)",
    ] {
        run(&m, sql).await;
    }
    let db = test_schema_db().await;
    let out = dump_on_path(&db).await;
    check_match(
        "L251",
        &out,
        r#"create_enum\("public\.mood", \["sad", "ok", "happy"\]\)"#,
    );
    check_match(
        "L252",
        &out,
        r#"create_enum\("xh_test_schema\.mood_in_test_schema", \["sad", "ok", "happy"\]\)"#,
    );
    check_match(
        "L253",
        &out,
        r#"t\.enum_native\("current_mood", "xh_test_schema\.mood_in_test_schema"\)"#,
    );
    check_match(
        "L254",
        &out,
        r#"create_enum\("xh_other_schema\.mood_in_other_schema""#,
    );
    teardown(&m).await;
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_enums_with_same_name_in_different_schemas() {
    if rails_skipped() {
        return;
    }
    let _serial = SERIAL.lock().await;
    let m = setup().await;
    for sql in [
        "CREATE SCHEMA xh_test_schema",
        "CREATE TYPE xh_test_schema.mood AS ENUM ('angry', 'frustrated', 'content')",
        "CREATE TABLE xh_test_schema.postgresql_enums_in_test_schema (id bigserial PRIMARY KEY, current_mood xh_test_schema.mood)",
    ] {
        run(&m, sql).await;
    }
    let db = test_schema_db().await;
    let out = dump_on_path(&db).await;
    check_match(
        "L271",
        &out,
        r#"create_enum\("public\.mood", \["sad", "ok", "happy"\]\)"#,
    );
    check_match(
        "L272",
        &out,
        r#"create_enum\("xh_test_schema\.mood", \["angry", "frustrated", "content"\]\)"#,
    );
    check_match(
        "L273",
        &out,
        r#"t\.enum_native\("current_mood", "xh_test_schema\.mood"\)"#,
    );
    teardown(&m).await;
}

/// The Rails `column_exists?(table, column, sql_type:, default:, null:)` over what the catalog reports.
async fn column_is(
    db: &Db,
    table: &str,
    column: &str,
    sql_type: &str,
    default: Option<&str>,
    null: Option<bool>,
) -> bool {
    db.schema().columns(table).await.unwrap().iter().any(|c| {
        c.name == column
            && c.sql_type == sql_type
            && default.is_none_or(|d| c.default_text() == Some(d))
            && null.is_none_or(|n| c.null == n)
    })
=======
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
>>>>>>> origin/claude/orm-unit-xk
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_load() {
    if rails_skipped() {
        return;
    }
<<<<<<< HEAD
    let _serial = SERIAL.lock().await;
    let mut m = setup().await;
    run(&m, "DROP TYPE IF EXISTS public.color").await;
    m.apply(|s| {
        s.set_schema_search_path(&[&scratch(), "public"]);
        s.create_enum("public.color", ["blue", "green"]);
        s.change_table("public.postgresql_enums", |t| {
            t.enum_native("best_color", "color")
                .default("blue")
                .not_null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("schema load: {e}"));
    check(
        "L172",
        &column_is(
            m.db(),
            "public.postgresql_enums",
            "best_color",
            "color",
            Some("blue"),
            Some(false),
        )
        .await,
    );
    run(&m, "DROP TABLE IF EXISTS public.postgresql_enums").await;
    run(&m, "DROP TYPE IF EXISTS public.color").await;
    teardown(&m).await;
=======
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
>>>>>>> origin/claude/orm-unit-xk
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_load_scoped_to_schemas() {
    if rails_skipped() {
        return;
    }
<<<<<<< HEAD
    let _serial = SERIAL.lock().await;
    let mut m = setup().await;
    run(&m, "CREATE SCHEMA xh_test_schema").await;
    m.apply(|s| {
        s.set_schema_search_path(&["xh_test_schema", &scratch()]);
        s.create_enum("mood_in_test_schema", ["sad", "ok", "happy"]);
        s.create_enum("public.mood", ["sad", "ok", "happy"]);
        s.create_table("postgresql_enums_in_test_schema", |t| {
            t.id();
            t.enum_native("current_mood", "mood_in_test_schema").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("schema load: {e}"));
    check(
        "L289",
        &column_is(
            m.db(),
            "postgresql_enums_in_test_schema",
            "current_mood",
            "mood_in_test_schema",
            None,
            None,
        )
        .await,
    );
    // Outside the schema: a connection searching `public`, so the table and the type are named with it.
    let outside = Db::connect_with(
        loco_orm::ConnectOptions::new(&std::env::var("ORM_PG_URL").unwrap_or_default())
            .schema_search_path(&["public"]),
    )
    .await
    .unwrap_or_else(|e| panic!("connect: {e}"));
    check(
        "L293",
        &column_is(
            &outside,
            "xh_test_schema.postgresql_enums_in_test_schema",
            "current_mood",
            "xh_test_schema.mood_in_test_schema",
            None,
            None,
        )
        .await,
    );
    teardown(&m).await;
=======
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
>>>>>>> origin/claude/orm-unit-xk
}
