//! `adapters/postgresql/hstore_test.rb` `hstore_with_serialized_attributes` (D3616): `serialize :tags,
//! coder: TagCollection` over an hstore column is `CodedHstore<TagCoder>` (EA, D708); the value read
//! back is the coder's type, and a replaced value is stored.
use std::collections::BTreeMap;

use loco_orm::pg::{CodedHstore, Hstore, HstoreCodec};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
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

#[model(table = "hstores")]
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
        raw::execute(sql).run(cx.db()).await.unwrap();
    }
    HstoreWithSerialize::new()
        .tags(Some(tags(&[("one", "two")])))
        .create(cx.db())
        .await
        .unwrap();
    let record = HstoreWithSerialize::query().one(cx.db()).await.unwrap();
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
        .tags(Some(tags(&[("three", "four")])))
        .update(cx.db())
        .await
        .unwrap();
    let again = HstoreWithSerialize::find(record.id, cx.db()).await.unwrap();
    check(
        "L333",
        &serde_json::json!(again.tags.map(|t| t.0 .0).unwrap_or_default()),
    );
}
