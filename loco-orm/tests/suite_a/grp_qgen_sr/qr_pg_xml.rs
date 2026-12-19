//! Rails `adapters/postgresql/xml_test.rb` (bucket pg-xml, D1056).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::Xml;
use loco_orm::prelude::*;
use loco_orm::raw;

use super::common;
use common::UpOnly;

#[model(table_name = "xml_data_type")]
pub struct XmlDataType {
    pub id: Id<XmlDataType>,
    pub payload: Option<Xml>,
}

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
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
    Some(db)
}

#[tokio::test]
async fn adapters__postgresql__xml__test_column() {
    let Some(db) = setup("qr_xml_a").await else {
        return;
    };
    let (ty,): (String,) = raw::query::<(String,)>(
        "SELECT data_type FROM information_schema.columns WHERE table_name = 'xml_data_type' \
         AND column_name = 'payload' AND table_schema = current_schema()",
    )
    .one()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(ty, "xml");
}

#[tokio::test]
async fn adapters__postgresql__xml__test_null_xml() {
    let Some(db) = setup("qr_xml_b").await else {
        return;
    };
    raw::execute("INSERT INTO xml_data_type (payload) VALUES (null)")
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
}

#[tokio::test]
async fn adapters__postgresql__xml__test_round_trip() {
    let Some(db) = setup("qr_xml_c").await else {
        return;
    };
    let data = XmlDataType::new()
        .set(XmlDataType::payload, Xml::new("<foo>bar</foo>"))
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(data.payload, Some(Xml::new("<foo>bar</foo>")));
    let again = XmlDataType::find(data.id).on(&db).await.unwrap();
    assert_eq!(again.payload, Some(Xml::new("<foo>bar</foo>")));
}

#[tokio::test]
async fn adapters__postgresql__xml__test_update_all() {
    let Some(db) = setup("qr_xml_d").await else {
        return;
    };
    let data = XmlDataType::new().create().on(&db).await.unwrap();
    XmlDataType::query()
        .all_rows()
        .change()
        .set(XmlDataType::payload, Xml::new("<bar>baz</bar>"))
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        XmlDataType::find(data.id).on(&db).await.unwrap().payload,
        Some(Xml::new("<bar>baz</bar>"))
    );
}
