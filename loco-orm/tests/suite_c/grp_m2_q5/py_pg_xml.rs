//! PostgreSQL `xml` columns (unit PY, D669): Rails `adapters/postgresql/xml_test.rb`.
//! `Xml` is a typed value that is sent as `xml` and read back as its text.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::F;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::Xml;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xml_data_type")]
pub struct XmlDataType {
    pub id: Id<XmlDataType>,
    pub payload: Option<Xml>,
}

async fn setup(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS xml_data_type")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute("DELETE FROM schema_migrations WHERE version = '20240101000000'")
        .run()
        .on(db)
        .await
        .ok();
    Migrator::new(
        db,
        Migrations::new().add(
            20_240_101_000_000,
            "xml",
            F(|s| {
                s.create_table("xml_data_type", |t| {
                    t.id();
                    t.xml("payload").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
}

#[tokio::test]
async fn xml_round_trips_on_postgres() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    setup(&db).await;

    // test_column: the column is `xml`.
    let ty = raw::query::<(String,)>(
        "SELECT format_type(atttypid, atttypmod) FROM pg_attribute \
         WHERE attrelid = 'xml_data_type'::regclass AND attname = 'payload'",
    )
    .one()
    .on(&db)
    .await
    .unwrap()
    .0;
    assert_eq!(ty, "xml");

    // test_null_xml
    raw::execute("INSERT INTO xml_data_type (payload) VALUES (NULL)")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        XmlDataType::query()
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap()
            .payload,
        None
    );

    // test_round_trip
    let row = XmlDataType::new()
        .set(XmlDataType::payload, Some(Xml("<foo>bar</foo>".to_owned())))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(row.payload, Some(Xml("<foo>bar</foo>".to_owned())));
    let back = XmlDataType::find(row.id).on(&db).await.unwrap();
    assert_eq!(back.payload, Some(Xml("<foo>bar</foo>".to_owned())));

    // test_update_all
    let blank = XmlDataType::new().create().on(&db).await.unwrap();
    XmlDataType::query()
        .all_rows()
        .change()
        .set(XmlDataType::payload, Some(Xml("<bar>baz</bar>".to_owned())))
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        XmlDataType::find(blank.id).on(&db).await.unwrap().payload,
        Some(Xml("<bar>baz</bar>".to_owned()))
    );

    // The server validates the document.
    let bad = XmlDataType::new()
        .set(XmlDataType::payload, Some(Xml("<foo>".to_owned())))
        .create()
        .on(&db)
        .await;
    assert!(bad.is_err());

    raw::execute("DROP TABLE xml_data_type")
        .run()
        .on(&db)
        .await
        .unwrap();
}
