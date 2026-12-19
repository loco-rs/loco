//! Rails `adapters/postgresql/bytea_test.rb`, the `deferred(oracle-trace)` rows (D1170). One
//! function per manifest id; the oracle has no trace for them yet, so none is flipped (D960).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::reflect::DbColumnType;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::raw;

use super::common;
use common::UpOnly;

#[model(table_name = "bytea_data_type")]
pub struct ByteaDataType {
    pub id: Id<ByteaDataType>,
    pub payload: Option<Vec<u8>>,
    pub serialized: Option<Vec<u8>>,
}

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("bytea_data_type", |t| {
                    t.id();
                    t.binary("payload").null();
                    t.binary("serialized").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_column() {
    let Some(db) = setup("hp_by1").await else {
        return;
    };
    let cols = db.schema().columns("bytea_data_type").await.unwrap();
    let c = cols.iter().find(|c| c.name == "payload").unwrap();
    assert_eq!(c.ty, DbColumnType::Blob);
    assert_eq!(c.sql_type, "bytea");
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_binary_columns_are_limitless_the_upper_limit_is_one_gb()
{
    let Some(db) = common::pg("hp_by2").await else {
        return;
    };
    // a limit on a binary column is dropped: PostgreSQL's `bytea` has none
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("limited", |t| {
                    t.binary("b").limit(100_000).null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let cols = db.schema().columns("limited").await.unwrap();
    assert_eq!(cols[0].sql_type, "bytea");
    assert_eq!(cols[0].limit, None);
    // over the 1 GB ceiling the migration is refused
    let over = Migrator::new(
        &db,
        Migrations::new().add(
            2,
            "m2",
            UpOnly(|s| {
                s.create_table("too_big", |t| {
                    t.binary("b").limit(4_294_967_295).null();
                });
            }),
        ),
    )
    .up()
    .await;
    assert!(over.is_err());
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_type_cast_binary_converts_the_encoding() {
    let Some(db) = setup("hp_by3").await else {
        return;
    };
    // text goes in as its UTF-8 bytes and comes back as bytes, never as text
    let data = "\u{1F}\u{8B}";
    let rec = ByteaDataType::new()
        .set(ByteaDataType::payload, data.as_bytes().to_vec())
        .create()
        .on(&db)
        .await
        .unwrap();
    let back = ByteaDataType::find(rec.id).on(&db).await.unwrap();
    assert_eq!(back.payload.unwrap(), data.as_bytes());
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_type_cast_binary_value() {
    let Some(db) = setup("hp_by4").await else {
        return;
    };
    let data = vec![0x1F_u8, 0x8B];
    let rec = ByteaDataType::new()
        .set(ByteaDataType::payload, data.clone())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        ByteaDataType::find(rec.id).on(&db).await.unwrap().payload,
        Some(data)
    );
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_type_case_nil() {
    let Some(db) = setup("hp_by5").await else {
        return;
    };
    let rec = ByteaDataType::new().create().on(&db).await.unwrap();
    assert_eq!(
        ByteaDataType::find(rec.id).on(&db).await.unwrap().payload,
        None
    );
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_read_value() {
    let Some(db) = setup("hp_by6").await else {
        return;
    };
    raw::execute("INSERT INTO bytea_data_type (payload) VALUES ('\\x1f')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let rec = ByteaDataType::query()
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rec.payload.as_deref(), Some(&[0x1F_u8][..]));
    rec.destroy().on(&db).await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_read_nil_value() {
    let Some(db) = setup("hp_by7").await else {
        return;
    };
    raw::execute("INSERT INTO bytea_data_type (payload) VALUES (null)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let rec = ByteaDataType::query()
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rec.payload, None);
    rec.destroy().on(&db).await.unwrap();
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_write_value() {
    let Some(db) = setup("hp_by8").await else {
        return;
    };
    let rec = ByteaDataType::new()
        .set(ByteaDataType::payload, vec![0x1F_u8])
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rec.payload.as_deref(), Some(&[0x1F_u8][..]));
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_write_binary() {
    let Some(db) = setup("hp_by9").await else {
        return;
    };
    // every byte value, including NUL and what is not UTF-8
    let data: Vec<u8> = (0..=255_u8).cycle().take(4096).collect();
    assert!(data.len() > 1);
    let rec = ByteaDataType::new()
        .set(ByteaDataType::payload, data.clone())
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rec.payload.as_ref(), Some(&data));
    let again = ByteaDataType::filter(ByteaDataType::id.eq(rec.id))
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.payload, Some(data));
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_write_nil() {
    let Some(db) = setup("hp_by10").await else {
        return;
    };
    let rec = ByteaDataType::new()
        .set(ByteaDataType::payload, None::<Vec<u8>>)
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rec.payload, None);
    let again = ByteaDataType::filter(ByteaDataType::id.eq(rec.id))
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(again.payload, None);
}
