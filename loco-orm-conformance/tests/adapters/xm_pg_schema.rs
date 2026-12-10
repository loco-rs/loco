//! `adapters/postgresql/schema_test.rb`, the two primary-key sequence rows (D3209): a table is
//! named with its schema (`test_schema.table_with_pk`).
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

const SCHEMA_NAME: &str = "test_schema";
const PK_TABLE_NAME: &str = "table_with_pk";
const UNMATCHED_SEQUENCE_NAME: &str = "unmatched_primary_key_default_value_seq";
const UNMATCHED_PK_TABLE_NAME: &str = "table_with_unmatched_sequence_for_pk";

/// The part of `SchemaTest#setup` these rows use.
async fn setup(cx: &Cx) {
    for sql in [
        format!("CREATE SCHEMA {SCHEMA_NAME}"),
        format!("CREATE TABLE {SCHEMA_NAME}.{PK_TABLE_NAME} (id serial primary key)"),
        format!("CREATE SEQUENCE {SCHEMA_NAME}.{UNMATCHED_SEQUENCE_NAME}"),
        format!(
            "CREATE TABLE {SCHEMA_NAME}.{UNMATCHED_PK_TABLE_NAME} (id integer NOT NULL DEFAULT \
             nextval('{SCHEMA_NAME}.{UNMATCHED_SEQUENCE_NAME}'::regclass), \
             CONSTRAINT unmatched_pkey PRIMARY KEY (id))"
        ),
    ] {
        raw::execute(&sql).run(cx.db()).await.unwrap();
    }
}

async fn select_value(cx: &Cx, sql: &str) -> i64 {
    raw::query::<(i64,)>(sql).one(cx.db()).await.unwrap().0
}

#[tokio::test]
async fn adapters__postgresql__schema__test_reset_pk_sequence() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let sequence_name = format!("{SCHEMA_NAME}.{UNMATCHED_SEQUENCE_NAME}");
    select_value(&cx, &format!("SELECT setval('{sequence_name}', 123)")).await;
    check(
        "L541",
        &select_value(&cx, &format!("SELECT nextval('{sequence_name}')")).await,
    );
    cx.db()
        .schema()
        .reset_pk_sequence(&format!("{SCHEMA_NAME}.{UNMATCHED_PK_TABLE_NAME}"))
        .await
        .unwrap();
    check(
        "L543",
        &select_value(&cx, &format!("SELECT nextval('{sequence_name}')")).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__schema__test_set_pk_sequence() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    setup(&cx).await;
    let table_name = format!("{SCHEMA_NAME}.{PK_TABLE_NAME}");
    let found = cx
        .db()
        .schema()
        .pk_and_sequence_for(&table_name)
        .await
        .unwrap()
        .unwrap();
    cx.db()
        .schema()
        .set_pk_sequence(&table_name, 123)
        .await
        .unwrap();
    let sequence = format!("{}.{}", found.schema, found.name);
    check(
        "L550",
        &select_value(&cx, &format!("SELECT nextval('{sequence}')")).await,
    );
    cx.db()
        .schema()
        .reset_pk_sequence(&table_name)
        .await
        .unwrap();
}
