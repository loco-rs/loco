//! `adapters/postgresql/hstore_test.rb` `hstore_with_serialized_attributes` (D3616): `serialize :tags,
//! coder: TagCollection` over an hstore column is `CodedHstore<TagCoder>` (EA, D708); the value read
//! back is the coder's type, and a replaced value is stored.
use std::collections::BTreeMap;

use loco_orm::pg::{CodedHstore, Hstore, HstoreCodec};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::oracle::{check_held, rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;

/// `PostgresqlHstoreTest::TagCollection`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct TagCollection(BTreeMap<String, String>);

pub struct TagCoder;
impl HstoreCodec for TagCoder {
    type Value = TagCollection;
    fn dump(value: &TagCollection) -> Hstore {
        value.0.clone().into_iter().collect()
    }
    fn load(store: Hstore) -> TagCollection {
        TagCollection(
            store
                .0
                .into_iter()
                .filter_map(|(k, v)| v.map(|v| (k, v)))
                .collect(),
        )
    }
}

fn tags(pairs: &[(&str, &str)]) -> CodedHstore<TagCoder> {
    CodedHstore(TagCollection(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
    ))
}

#[model(table_name = "hstores")]
pub struct HstoreWithSerialize {
    pub id: Id<HstoreWithSerialize>,
    pub tags: Option<CodedHstore<TagCoder>>,
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_hstore_with_serialized_attributes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    for sql in [
        "CREATE EXTENSION IF NOT EXISTS hstore",
        "CREATE TABLE hstores (id serial PRIMARY KEY, tags hstore DEFAULT '')",
    ] {
        raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    HstoreWithSerialize::new()
        .set(HstoreWithSerialize::tags, Some(tags(&[("one", "two")])))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let record = HstoreWithSerialize::query()
        .sole()
        .on(cx.db())
        .await
        .unwrap();
    // `assert_instance_of TagCollection, record.tags`: the coder's type is what the column reads.
    let read: Option<&TagCollection> = record.tags.as_ref().map(|t| &t.0);
    // Not just any value: the stored hstore went through the coder into its own type, with its content.
    check_held(
        "L329",
        &["assert_instance_of"],
        read == Some(&tags(&[("one", "two")]).0),
    );
    check(
        "L330",
        &serde_json::json!(read.map(|t| t.0.clone()).unwrap_or_default()),
    );
    let record = record
        .change()
        .set(HstoreWithSerialize::tags, Some(tags(&[("three", "four")])))
        .update()
        .on(cx.db())
        .await
        .unwrap();
    let again = HstoreWithSerialize::find(record.id)
        .on(cx.db())
        .await
        .unwrap();
    check(
        "L333",
        &serde_json::json!(again.tags.map(|t| t.0 .0).unwrap_or_default()),
    );
}

/// `record.dup`: the copy holds the coded value too.
#[tokio::test]
async fn adapters__postgresql__hstore__test_clone_hstore_with_serialized_attributes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    for sql in [
        "CREATE EXTENSION IF NOT EXISTS hstore",
        "CREATE TABLE hstores (id serial PRIMARY KEY, tags hstore DEFAULT '')",
    ] {
        raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    HstoreWithSerialize::new()
        .set(HstoreWithSerialize::tags, Some(tags(&[("one", "two")])))
        .create()
        .on(cx.db())
        .await
        .unwrap();
    let record = HstoreWithSerialize::query()
        .sole()
        .on(cx.db())
        .await
        .unwrap();
    let dupe = HstoreWithSerialize::new_from(&record);
    let copied = dupe.attribute(HstoreWithSerialize::tags).map(|t| t.0 .0);
    check("L340", &serde_json::json!(copied));
}

/// `Hstore` over `hstores.tags` with no coder.
#[model(table_name = "hstores")]
pub struct PlainHstore {
    pub id: Id<PlainHstore>,
    pub tags: Option<Hstore>,
}

/// A Hash as Rails prints it: the keys and the values are the JSON's.
fn as_hash(store: &Hstore) -> serde_json::Value {
    serde_json::json!(store
        .0
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect::<BTreeMap<_, _>>())
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_cast_value_on_write() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&[]).await;
    for sql in [
        "CREATE EXTENSION IF NOT EXISTS hstore",
        "CREATE TABLE hstores (id serial PRIMARY KEY, tags hstore DEFAULT '')",
    ] {
        raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    // `Hstore.new tags: { "bool" => true, "number" => 5 }`: the values as given, whose text is what the column holds.
    let given: [(&str, serde_json::Value); 2] = [("bool", true.into()), ("number", 5.into())];
    let draft = PlainHstore::new().set(
        PlainHstore::tags,
        Some(given.iter().cloned().collect::<Hstore>()),
    );
    unchecked(
        "L105",
        &["assert_equal"],
        "the draft holds the typed store: the values are text once collected, and `tags_before_type_cast` has no other form",
    );
    check(
        "L106",
        &draft.attribute(PlainHstore::tags).as_ref().map(as_hash),
    );
    let saved = draft.create().on(cx.db()).await.unwrap();
    let again = PlainHstore::find(saved.id).on(cx.db()).await.unwrap();
    check("L108", &as_hash(&again.tags.unwrap_or_default()));
}

/// A `ProtectedParams` (`to_unsafe_h`): anything that yields its pairs.
struct ProtectedParams(BTreeMap<String, String>);

impl IntoIterator for ProtectedParams {
    type Item = (String, String);
    type IntoIter = std::collections::btree_map::IntoIter<String, String>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

#[tokio::test]
async fn adapters__postgresql__hstore__test_supports_to_unsafe_h_values() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let params = ProtectedParams(BTreeMap::from([("hi".to_owned(), "hi".to_owned())]));
    let store: Hstore = params.into_iter().collect();
    check("L349", &store.to_text());
}
