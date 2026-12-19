//! Rails `adapters/postgresql/bit_string_test.rb` and `quoting_test.rb#test_quote_bit_string`
//! (bucket pg-bit-string, D1167). `BitString` is a typed value: a string that is not bits (or
//! `0x` hex) does not parse, so it never reaches the database, and there is nothing to quote.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::BitString;
use loco_orm::prelude::*;

use super::common;
use common::UpOnly;

#[model(table_name = "postgresql_bit_strings")]
pub struct PostgresqlBitString {
    pub id: Id<PostgresqlBitString>,
    pub a_bit: Option<BitString>,
    pub a_bit_varying: Option<BitString>,
    pub another_bit: Option<BitString>,
    pub another_bit_varying: Option<BitString>,
}

fn bits(s: &str) -> BitString {
    s.parse().unwrap()
}

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("postgresql_bit_strings", |t| {
                    t.id();
                    t.bit("a_bit", 8).default_sql("'00000011'");
                    t.bit_varying("a_bit_varying", 4).default_sql("'0011'");
                    t.bit_unsized("another_bit").null();
                    t.bit_varying_unsized("another_bit_varying").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

async fn sql_type(db: &Db, col: &str) -> (String, bool) {
    let cols = db.schema().columns("postgresql_bit_strings").await.unwrap();
    let c = cols.iter().find(|c| c.name == col).unwrap();
    (c.sql_type.clone(), c.array)
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_bit_string_column() {
    let Some(db) = setup("hp_bit_col").await else {
        return;
    };
    assert_eq!(sql_type(&db, "a_bit").await, ("bit(8)".to_owned(), false));
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_bit_string_varying_column() {
    let Some(db) = setup("hp_bit_var").await else {
        return;
    };
    assert_eq!(
        sql_type(&db, "a_bit_varying").await,
        ("bit varying(4)".to_owned(), false)
    );
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_default() {
    let Some(db) = setup("hp_bit_default").await else {
        return;
    };
    let r = PostgresqlBitString::new().create().on(&db).await.unwrap();
    let r = PostgresqlBitString::find(r.id).on(&db).await.unwrap();
    assert_eq!(r.a_bit.unwrap().to_string(), "00000011");
    assert_eq!(r.a_bit_varying.unwrap().to_string(), "0011");
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_assigning_invalid_hex_string_raises_exception() {
    let Some(db) = setup("hp_bit_invalid").await else {
        return;
    };
    // hex without the `0x` marker is not bits: refused when parsed, before any statement
    assert!("FF".parse::<BitString>().is_err());
    assert!("F".parse::<BitString>().is_err());
    // a value of the wrong length is the server's error, not a silent cut
    assert!(PostgresqlBitString::new()
        .set(PostgresqlBitString::a_bit, bits("1111"))
        .create()
        .on(&db)
        .await
        .is_err());
    assert!(PostgresqlBitString::new()
        .set(PostgresqlBitString::a_bit_varying, bits("11111"))
        .create()
        .on(&db)
        .await
        .is_err());
}

#[tokio::test]
async fn adapters__postgresql__bit_string__test_roundtrip() {
    let Some(db) = setup("hp_bit_roundtrip").await else {
        return;
    };
    let r = PostgresqlBitString::new()
        .set(PostgresqlBitString::a_bit, bits("00001010"))
        .set(PostgresqlBitString::a_bit_varying, bits("0101"))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(r.a_bit.as_ref().unwrap().to_string(), "00001010");
    assert_eq!(r.a_bit_varying.as_ref().unwrap().to_string(), "0101");
    assert!(r.another_bit.is_none() && r.another_bit_varying.is_none());
    let r = r
        .change()
        .set(PostgresqlBitString::a_bit, bits("11111111"))
        .set(PostgresqlBitString::a_bit_varying, bits("0xF"))
        .update()
        .on(&db)
        .await
        .unwrap();
    let r = PostgresqlBitString::find(r.id).on(&db).await.unwrap();
    assert_eq!(r.a_bit.unwrap().to_string(), "11111111");
    assert_eq!(r.a_bit_varying.unwrap().to_string(), "1111");
}

#[test]
fn adapters__postgresql__quoting__test_quote_bit_string() {
    // Rails: a non-bit string serialises to nil, so nothing is quoted into SQL.
    let value = "'); SELECT * FROM users; /*\n01\n*/--";
    assert!(value.parse::<BitString>().is_err());
    assert!(BitString::parse(value).is_none());
}
