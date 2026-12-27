//! Rails `adapters/postgresql/schema_test.rb` sequence rows: `pk_and_sequence_for`,
//! `reset_pk_sequence!` and `set_pk_sequence!` on schema-qualified tables, including a key
//! whose default draws from a sequence the column does not own. PostgreSQL only: skipped when
//! `ORM_PG_URL` is not set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::reflect::Reflect;
use loco_orm::{raw, Db};

/// Rails' fixture: a `serial` key table, and a key drawing from an unowned sequence. The
/// fixture DDL is raw (no typed form for an unowned `nextval` default); the code under test
/// is the typed schema API.
async fn setup(schema: &str) -> Option<Db> {
    let db = common::pg(schema).await?;
    for sql in [
        format!("CREATE TABLE {schema}.table_with_pk (id serial primary key)"),
        format!("CREATE SEQUENCE {schema}.unmatched_primary_key_default_value_seq"),
        format!(
            "CREATE TABLE {schema}.table_with_unmatched_sequence_for_pk (id integer NOT NULL \
             DEFAULT nextval('{schema}.unmatched_primary_key_default_value_seq'::regclass), \
             CONSTRAINT unmatched_pkey PRIMARY KEY (id))"
        ),
    ] {
        raw::execute(&sql).run().on(&db).await.unwrap();
    }
    Some(db)
}

async fn next(db: &Db, sequence: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT nextval('{sequence}')"))
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap()
        .0
}

#[tokio::test]
async fn test_pk_and_sequence_for() {
    let schema = "cm_seq_pk";
    let Some(db) = setup(schema).await else {
        return;
    };
    let serial = db
        .schema()
        .pk_and_sequence_for(&format!("{schema}.table_with_pk"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(serial.column, "id");
    assert_eq!(
        {
            let name = serial.sequence.as_ref().unwrap();
            (name.schema(), name.name())
        },
        (Some(schema), "table_with_pk_id_seq")
    );
    let unmatched = db
        .schema()
        .pk_and_sequence_for(&format!("{schema}.table_with_unmatched_sequence_for_pk"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        {
            let name = unmatched.sequence.as_ref().unwrap();
            (name.schema(), name.name())
        },
        (Some(schema), "unmatched_primary_key_default_value_seq")
    );
}

/// A UUID key has a column and no sequence; a key with neither default is no answer.
#[tokio::test]
async fn a_uuid_key_has_no_sequence() {
    let schema = "cm_seq_uuid";
    let Some(db) = setup(schema).await else {
        return;
    };
    for sql in [
        format!("CREATE TABLE {schema}.u (id uuid PRIMARY KEY DEFAULT gen_random_uuid())"),
        format!("CREATE TABLE {schema}.plain (id bigint PRIMARY KEY)"),
    ] {
        raw::execute(&sql).run().on(&db).await.unwrap();
    }
    let reader = db.schema();
    let key = reader.pk_and_sequence_for(&format!("{schema}.u")).await;
    let key = key.unwrap().unwrap();
    assert_eq!((key.column.as_str(), key.sequence), ("id", None));
    reader
        .set_pk_sequence(&format!("{schema}.u"), 5)
        .await
        .unwrap();
    let plain = reader.pk_and_sequence_for(&format!("{schema}.plain")).await;
    assert_eq!(plain.unwrap(), None);
}

#[tokio::test]
async fn test_reset_pk_sequence() {
    let schema = "cm_seq_reset";
    let Some(db) = setup(schema).await else {
        return;
    };
    let sequence = format!("{schema}.unmatched_primary_key_default_value_seq");
    raw::query::<(i64,)>(&format!("SELECT setval('{sequence}', 123)"))
        .first()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(next(&db, &sequence).await, 124);
    db.schema()
        .reset_pk_sequence(&format!("{schema}.table_with_unmatched_sequence_for_pk"))
        .await
        .unwrap();
    assert_eq!(next(&db, &sequence).await, 1);
}

#[tokio::test]
async fn test_set_pk_sequence() {
    let schema = "cm_seq_set";
    let Some(db) = setup(schema).await else {
        return;
    };
    let table = format!("{schema}.table_with_pk");
    let seq = db
        .schema()
        .pk_and_sequence_for(&table)
        .await
        .unwrap()
        .unwrap();
    db.schema().set_pk_sequence(&table, 123).await.unwrap();
    assert_eq!(next(&db, &seq.sequence.unwrap().quoted()).await, 124);
    db.schema().reset_pk_sequence(&table).await.unwrap();
}
