//! `adapters/postgresql/enum_test.rb`, the schema-dump rows (D2722): the dump of a table whose column is a native
//! enum, after the type is renamed, given values or has a value renamed.
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::raw;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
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

struct AddEnumValues;
impl Change for AddEnumValues {
    fn up(&self, s: &mut Schema) {
        s.add_enum_value_with("mood", "angry", |v| {
            v.before("ok");
        });
        s.add_enum_value_with("mood", "nervous", |v| {
            v.after("ok");
        });
        s.add_enum_value("mood", "glad");
        for value in ["glad", "curious"] {
            s.add_enum_value_with("mood", value, |v| {
                v.if_not_exists();
            });
        }
    }
}

/// Rails `rename_enum :mood, :feeling` and `rename_enum :mood, to: :feeling`: one call here.
struct RenameEnum;
impl Change for RenameEnum {
    fn up(&self, s: &mut Schema) {
        s.rename_enum("mood", "feeling");
    }
}

struct RenameEnumValue;
impl Change for RenameEnumValue {
    fn up(&self, s: &mut Schema) {
        s.rename_enum_value("mood", "ok", "okay");
    }
}

/// `@connection.<op>`, as a migration writes it.
async fn migrate(cx: &Cx, change: impl Change + 'static) {
    Migrator::new(cx.db(), Migrations::new().add(1, "change_enum", change))
        // The fixture schema has Rails' own `schema_migrations`, of one column.
        .ledger_table("enum_migrations")
        .up()
        .await
        .unwrap();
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
        r#"t\.enum_native\("good_mood", "mood"\)\.default_sql\("'happy'"\);"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__enum__test_schema_dump_renamed_enum() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    migrate(&cx, RenameEnum).await;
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
    migrate(&cx, RenameEnum).await;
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
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    migrate(&cx, AddEnumValues).await;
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
    migrate(&cx, RenameEnumValue).await;
    let out = dump(&cx).await;
    check_match(
        "L158",
        &out,
        r#"s\.create_enum\("mood", \["sad", "okay", "happy"\]\)"#,
    );
}
