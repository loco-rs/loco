//! `adapters/postgresql/enum_test.rb`, the schema-dump rows (D2722): the dump of a table whose column is a native
//! enum, after the type is renamed, given values or has a value renamed.
use loco_orm::raw;
use loco_orm_conformance::oracle::{
    check_match, known_gap, rails_skipped, Dialect as OracleDialect,
};
use loco_orm_conformance::prelude::*;

/// `setup`: `create_enum("mood", ..)` and `postgresql_enums`.
async fn setup(cx: &Cx) {
    run(cx, "CREATE TYPE mood AS ENUM ('sad', 'ok', 'happy')").await;
    run(
        cx,
        "CREATE TABLE postgresql_enums (id bigserial PRIMARY KEY, current_mood mood)",
    )
    .await;
}

async fn run(cx: &Cx, sql: &str) {
    raw::execute(sql)
        .run()
        .on(cx.db())
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// `dump_table_schema "postgresql_enums"`.
async fn dump(cx: &Cx) -> String {
    cx.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["postgresql_enums"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    run(
        &cx,
        "ALTER TABLE postgresql_enums ADD COLUMN good_mood mood NOT NULL DEFAULT 'happy'",
    )
    .await;
    let out = dump(&cx).await;
    check_match(
        "L106",
        &out,
        r"// Note that some types may not work with other database engines\. Be careful if changing database\.",
    );
    check_match(
        "L108",
        &out,
        r#"s\.create_enum\("mood", \["sad", "ok", "happy"\]\)"#,
    );
    check_match("L110", &out, r#"t\.enum_native\("current_mood", "mood"\)"#);
    check_match(
        "L111",
        &out,
        r#"t\.enum_native\("good_mood", "mood"\)\.default_sql\("'happy'"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_renamed_enum() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    run(&cx, "ALTER TYPE mood RENAME TO feeling").await;
    let out = dump(&cx).await;
    check_match(
        "L119",
        &out,
        r#"s\.create_enum\("feeling", \["sad", "ok", "happy"\]\)"#,
    );
    check_match(
        "L121",
        &out,
        r#"t\.enum_native\("current_mood", "feeling"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_renamed_enum_with_to_option() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    run(&cx, "ALTER TYPE mood RENAME TO feeling").await;
    let out = dump(&cx).await;
    check_match(
        "L129",
        &out,
        r#"s\.create_enum\("feeling", \["sad", "ok", "happy"\]\)"#,
    );
    check_match(
        "L131",
        &out,
        r#"t\.enum_native\("current_mood", "feeling"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_added_enum_value() {
    // `@connection.add_enum_value`: a migration has no such call, and the statements below are written by hand.
    if known_gap(OracleDialect::Postgres, "add-enum-value") {
        return;
    }
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    for sql in [
        "ALTER TYPE mood ADD VALUE 'angry' BEFORE 'ok'",
        "ALTER TYPE mood ADD VALUE 'nervous' AFTER 'ok'",
        "ALTER TYPE mood ADD VALUE 'glad'",
        "ALTER TYPE mood ADD VALUE IF NOT EXISTS 'glad'",
        "ALTER TYPE mood ADD VALUE IF NOT EXISTS 'curious'",
    ] {
        run(&cx, sql).await;
    }
    let out = dump(&cx).await;
    check_match(
        "L148",
        &out,
        r#"s\.create_enum\("mood", \["sad", "angry", "ok", "nervous", "happy", "glad", "curious"\]\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_renamed_enum_value() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    run(&cx, "ALTER TYPE mood RENAME VALUE 'ok' TO 'okay'").await;
    let out = dump(&cx).await;
    check_match(
        "L158",
        &out,
        r#"s\.create_enum\("mood", \["sad", "okay", "happy"\]\)"#,
    );
}
