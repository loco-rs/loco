//! `serialize :col, coder: ..` over a PostgreSQL array column and a `bytea` column (D2622): the coder is an attribute type
//! whose column value is the array or the bytes. `array_test.rb` `test_array_with_serialized_attributes` and
//! `bytea_test.rb` `test_serialize`.
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use serde_json::json;

/// `MyTags` (`array_test.rb:55`): `load(tags)` wraps the array, `dump(object)` is `to_a`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyTags(pub Vec<String>);

pub struct MyTagsCoder;

impl AttributeType for MyTagsCoder {
    type Value = MyTags;
    type Db = Vec<String>;
    fn cast(_: AttributeInput) -> loco_orm::Result<Option<MyTags>> {
        Ok(None)
    }
    fn deserialize(db: Vec<String>) -> MyTags {
        MyTags(db)
    }
    fn serialize(value: &MyTags) -> Vec<String> {
        value.0.clone()
    }
}

#[model(table_name = "pg_array_tags")]
pub struct SerializedPgArray {
    pub id: Id<SerializedPgArray>,
    pub tags: Option<Attr<MyTagsCoder>>,
}

#[tokio::test]
async fn adapters__postgresql__array__test_array_with_serialized_attributes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    raw::execute(
        "CREATE TABLE pg_array_tags (id bigserial PRIMARY KEY, tags character varying(255)[])",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
    SerializedPgArray::new()
        .set(
            SerializedPgArray::tags,
            Attr(MyTags(vec!["one".to_owned(), "two".to_owned()])),
        )
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let record = SerializedPgArray::query()
        .first()
        .on(cx.db())
        .await
        .unwrap()
        .unwrap();
    // `assert_instance_of MyTags, record.tags`: the reader answers the coder's own class.
    let tags: Option<&MyTags> = record.tags.as_ref().map(|a| &a.0);
    check(
        "L74",
        &tags.map(|_| json!({ "__class": "PostgresqlArrayTest::MyTags" })),
    );
    check("L75", &tags.map(|t| t.0.clone()));
    let saved = record
        .change()
        .set(
            SerializedPgArray::tags,
            Attr(MyTags(vec!["three".to_owned(), "four".to_owned()])),
        )
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let again = SerializedPgArray::find(saved.id).on(cx.db()).await.unwrap();
    check("L80", &again.tags.map(|a| a.0 .0));
}

/// `Serializer` (`bytea_test.rb:114`): `load` and `dump` return the string as it is.
pub struct PassThrough;

impl AttributeType for PassThrough {
    type Value = String;
    type Db = Vec<u8>;
    fn cast(_: AttributeInput) -> loco_orm::Result<Option<String>> {
        Ok(None)
    }
    fn deserialize(db: Vec<u8>) -> String {
        String::from_utf8_lossy(&db).into_owned()
    }
    fn serialize(value: &String) -> Vec<u8> {
        value.clone().into_bytes()
    }
}

#[model(table_name = "bytea_serialized")]
pub struct ByteaSerialized {
    pub id: Id<ByteaSerialized>,
    pub serialized: Option<Attr<PassThrough>>,
}

#[tokio::test]
async fn adapters__postgresql__bytea__test_serialize() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    raw::execute("CREATE TABLE bytea_serialized (id bigserial PRIMARY KEY, serialized bytea)")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    let saved = ByteaSerialized::new()
        .set(ByteaSerialized::serialized, Attr("hello world".to_owned()))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let back = ByteaSerialized::find(saved.id).on(cx.db()).await.unwrap();
    check("L127", &back.serialized.map(|a| a.0));
}

/// `serialize :tags, type: Array` over an array column: refused.
#[tokio::test]
async fn adapters__postgresql__array__test_not_compatible_with_serialize_array() {
    use loco_orm::migrate::reflect::Reflect;
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    raw::execute(
        "CREATE TABLE pg_array_tags (id bigserial PRIMARY KEY, tags character varying(255)[])",
    )
    .run()
    .on(cx.db())
    .await
    .unwrap();
    check(
        "L54",
        &cx.db()
            .schema()
            .check_coded_columns::<loco_orm_conformance::ar::assoc::xg::CodedArrayTags>()
            .await
            .map(|()| true),
    );
}
