//! `adapters/postgresql/uuid_test.rb`, the column-default and schema-dump rows (D2721): a `uuid_data_type`
//! column default, the shorthand dump, the uuid primary key's reflection and its dumped default.
use loco_orm::raw;
use loco_orm::reflect::DbDefault;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::{check_match, rails_skipped};
use loco_orm_conformance::prelude::*;

async fn run(cx: &Cx, sql: &str) {
    raw::execute(sql)
        .run()
        .on(cx.db())
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// `dump_table_schema table`.
async fn dump_table(cx: &Cx, table: &str) -> String {
    cx.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&[table]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_uuid_column_default() {
    if rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("uuid_data_type", |t| {
            t.id();
            t.uuid("guid").null();
        });
        s.add_column("uuid_data_type", "thingy", |c| {
            c.uuid().not_null().default_sql("gen_random_uuid()");
        });
    })
    .await
    .unwrap();
    let column = m
        .db()
        .schema()
        .column("uuid_data_type", "thingy")
        .await
        .unwrap()
        .unwrap();
    let function = match column.default {
        Some(DbDefault::Expression(text)) => Some(text),
        _ => None,
    };
    check("L52", &function);
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_schema_dump_with_shorthand() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    run(
        &cx,
        "CREATE TABLE uuid_data_type (id bigserial PRIMARY KEY, guid uuid)",
    )
    .await;
    check_match(
        "L192",
        &dump_table(&cx, "uuid_data_type").await,
        r#"t\.uuid\("guid"\)"#,
    );
}

async fn pg_uuids(cx: &Cx) {
    run(
        cx,
        "CREATE TABLE pg_uuids (id uuid PRIMARY KEY DEFAULT uuid_generate_v1(), name varchar, \
         other_uuid uuid DEFAULT uuid_generate_v4())",
    )
    .await;
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_pk_and_sequence_for_uuid_primary_key() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    pg_uuids(&cx).await;
    let schema = cx.db().schema();
    // A uuid key has a column and no sequence.
    check(
        "L271",
        &schema
            .primary_key("pg_uuids")
            .await
            .unwrap()
            .into_iter()
            .next(),
    );
    check(
        "L272",
        &schema
            .pk_and_sequence_for("pg_uuids")
            .await
            .unwrap()
            .map(|p| p.name),
    );
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_schema_dumper_for_uuid_primary_key() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    pg_uuids(&cx).await;
    let out = dump_table(&cx, "pg_uuids").await;
    check_match(
        "L277",
        &out,
        r#"t\.uuid\("id"\)\.primary_key\(\)\.default_sql\("uuid_generate_v1\(\)"\)"#,
    );
    check_match(
        "L278",
        &out,
        r#"t\.uuid\("other_uuid"\)\.null\(\)\.default_sql\("uuid_generate_v4\(\)"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_schema_dumper_for_uuid_primary_key_with_custom_default() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    run(
        &cx,
        "CREATE FUNCTION my_uuid_generator() RETURNS uuid AS $$ SELECT * FROM uuid_generate_v4() $$ LANGUAGE SQL VOLATILE",
    )
    .await;
    run(
        &cx,
        "CREATE TABLE pg_uuids_2 (id uuid PRIMARY KEY DEFAULT my_uuid_generator(), name varchar, \
         other_uuid_2 uuid DEFAULT my_uuid_generator())",
    )
    .await;
    let out = dump_table(&cx, "pg_uuids_2").await;
    check_match(
        "L283",
        &out,
        r#"t\.uuid\("id"\)\.primary_key\(\)\.default_sql\("my_uuid_generator\(\)"\)"#,
    );
    check_match(
        "L284",
        &out,
        r#"t\.uuid\("other_uuid_2"\)\.null\(\)\.default_sql\("my_uuid_generator\(\)"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_schema_dumper_for_uuid_primary_key_default() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    run(
        &cx,
        "CREATE TABLE pg_uuids_3 (id uuid PRIMARY KEY DEFAULT gen_random_uuid(), name varchar)",
    )
    .await;
    let out = dump_table(&cx, "pg_uuids_3").await;
    check_match(
        "L290",
        &out,
        r#"t\.uuid\("id"\)\.primary_key\(\)\.default_sql\("gen_random_uuid\(\)"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_schema_dumper_for_uuid_primary_key_with_default_override_via_nil(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    run(
        &cx,
        "CREATE TABLE pg_uuids (id uuid PRIMARY KEY, name varchar)",
    )
    .await;
    let out = dump_table(&cx, "pg_uuids").await;
    check_match("L345", &out, r#"t\.uuid\("id"\)\.primary_key\(\);"#);
}

/// `Class.new(ActiveRecord::Migration[5.0]) { create_table("pg_uuids_4", id: :uuid ..) }`, then `dump_table_schema`.
async fn legacy_uuid_dump(no_default: bool) -> (String, loco_orm_conformance::mig::Mig) {
    use loco_orm::migrate::Compat;
    let mut m = loco_orm_conformance::mig::Mig::new().await;
    // Into the scratch schema: an install left in `public` would be out of the search path's sight.
    m.execute("DROP EXTENSION IF EXISTS \"uuid-ossp\" CASCADE")
        .await
        .unwrap();
    m.execute("CREATE EXTENSION \"uuid-ossp\"").await.unwrap();
    m.execute("DROP TABLE IF EXISTS pg_uuids_4").await.unwrap();
    m.apply(move |s| {
        s.compat(Compat::V5_0);
        s.create_table("pg_uuids_4", |t| {
            let id = t.uuid_id();
            if no_default {
                id.no_default();
            }
        });
    })
    .await
    .unwrap_or_else(|e| panic!("pg_uuids_4: {e}"));
    let out = m
        .db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["pg_uuids_4"]))
        .await
        .unwrap()
        .render();
    m.execute("DROP TABLE IF EXISTS pg_uuids_4").await.unwrap();
    (out, m)
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_schema_dumper_for_uuid_primary_key_default_in_legacy_migration(
) {
    if rails_skipped() {
        return;
    }
    let (out, _m) = legacy_uuid_dump(false).await;
    check_match(
        "L311",
        &out,
        r#"t\.uuid\("id"\)\.primary_key\(\)\.default_sql\("uuid_generate_v4\(\)"\)"#,
    );
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_schema_dumper_for_uuid_primary_key_with_default_nil_in_legacy_migration(
) {
    if rails_skipped() {
        return;
    }
    let (out, _m) = legacy_uuid_dump(true).await;
    check_match("L363", &out, r#"t\.uuid\("id"\)\.primary_key\(\);"#);
}
