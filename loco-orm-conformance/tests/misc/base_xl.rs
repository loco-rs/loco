//! `base_test.rb` rows reopened in the sprint (XL, D3116).
#![allow(non_snake_case)]

use loco_orm::reflect::Reflect;
use loco_orm::NewRow;
use loco_orm_conformance::ar::ds::DsPost;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::c::{Category, CpkBook};
use loco_orm_conformance::schema::p::Project;
use loco_orm_conformance::schema::t::Topic;
use loco_orm_conformance::ser::bind;

#[tokio::test]
async fn base__test_arel_attribute_normalization() {
    let _cx = Cx::new(&[]).await;
    fn column_name<C: loco_orm::Column>(_: C) -> &'static str {
        C::NAME
    }
    // `Post.arel_table[:text]` is the `body` attribute (`alias_attribute :text, :body`); the string and symbol spellings of
    // `:body` are one Rust column.
    check_held(
        "L124",
        &["assert_equal"],
        column_name(DsPost::body) == "body",
    );
    check_held(
        "L125",
        &["assert_equal"],
        column_name(DsPost::text) == "body",
    );
}

#[tokio::test]
async fn base__test_attributes() {
    let cx = Cx::new(&[]).await;
    let category = Category::new()
        .set(Category::name, "Ruby")
        .unsaved(cx.db())
        .await
        .unwrap();
    let attributes: serde_json::Map<String, serde_json::Value> = category
        .attributes()
        .into_iter()
        .map(|(name, value)| (name.to_owned(), bind(&value)))
        .collect();
    check_held("L937", &["assert_instance_of"], !attributes.is_empty());
    check("L938", &serde_json::Value::Object(attributes));
}

#[tokio::test]
async fn base__test_sequence_name_for_cpk_model() {
    let cx = Cx::new(&[]).await;
    check(
        "L1376",
        &cx.db().schema().sequence_name::<CpkBook>().await.unwrap(),
    );
}

#[tokio::test]
async fn base__test_sequence_name_with_abstract_class() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    // `k.reset_sequence_name` reads the same sequence `k.sequence_name` did; the abstract parent adds nothing.
    let reflect = cx.db().schema();
    let first = reflect.sequence_name::<Project>().await.unwrap();
    let again = reflect.sequence_name::<Project>().await.unwrap();
    // `assert_equal k.reset_sequence_name, orig_name` (L1372): the value is the reset name, and it must be the first.
    let same = if first == again {
        again
    } else {
        Some(format!("{again:?} != {first:?}"))
    };
    check("L1372", &same);
}

/// `Topic` with the `updated_at` Rails stamps.
#[model(table_name = "topics")]
struct StampedTopic {
    id: Id<StampedTopic>,
    title: Option<String>,
    updated_at: Timestamp,
}

#[tokio::test]
async fn base__test_previously_changed_dup() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = StampedTopic::query()
        .order(StampedTopic::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let saved = topic
        .change()
        .set(StampedTopic::title, "<3<3<3")
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    let t2 = saved.dup();
    let text = |s: &loco_orm::Saved<StampedTopic>| -> serde_json::Value {
        s.saved_changes()
            .iter()
            .map(|change| {
                let name = change.column().name();
                let pair = if name == "title" {
                    [
                        change.was(StampedTopic::title),
                        change.now(StampedTopic::title),
                    ]
                    .ser()
                } else {
                    [
                        change.was(StampedTopic::updated_at),
                        change.now(StampedTopic::updated_at),
                    ]
                    .ser()
                };
                (name.to_owned(), pair)
            })
            .collect()
    };
    let first = text(&saved);
    check("L246", &(first == text(&t2)).then_some(first));
    let again = saved
        .change()
        .set(StampedTopic::title, "lolwut")
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    let differ = text(&again) != text(&t2);
    check("L251", &differ.then(|| text(&t2)));
}

#[tokio::test]
async fn base__test_column_types_on_queries_on_sqlite() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["topics"]).await;
    let result = loco_orm::raw::exec_query("SELECT id, last_read, created_at FROM topics")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    check("L1694", &result.declared_type("id").unwrap());
    check("L1695", &result.declared_type("last_read").unwrap());
    check("L1696", &result.declared_type("created_at").unwrap());
    check_held(
        "L1697",
        &["assert_equal"],
        result.declared_type_at(0) == result.declared_type("id"),
    );
    check_held(
        "L1698",
        &["assert_equal"],
        result.declared_type_at(1) == result.declared_type("last_read"),
    );
    check_held(
        "L1699",
        &["assert_equal"],
        result.declared_type_at(2) == result.declared_type("created_at"),
    );
}

#[tokio::test]
async fn base__test_column_types_on_queries_on_postgresql() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let result = loco_orm::raw::exec_query("SELECT 1 AS test")
        .run()
        .on(cx.db())
        .await
        .unwrap();
    check("L1687", &result.declared_type("test").unwrap());
}

/// `Class.new(ActiveRecord::Type::Value) { def cast(value) "t.lo" end }`.
pub struct AlwaysTlo;

impl loco_orm::Codec for AlwaysTlo {
    type Value = String;
    fn dump(value: &String) -> Option<String> {
        Some(value.clone())
    }
    fn load(_text: Option<&str>) -> std::result::Result<String, String> {
        Ok("t.lo".to_owned())
    }
}

/// `Topic.instantiate(attrs, "author_name" => typecast.new)`: a row is given another type for a column by
/// reading it into another model of the table.
#[model(table_name = "topics")]
pub struct TypecastTopic {
    pub id: Id<TypecastTopic>,
    pub author_name: Option<loco_orm::Coded<AlwaysTlo>>,
}

#[tokio::test]
async fn base__test_column_types_typecast() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = loco_orm_conformance::models::Topic::first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1667", &topic.author_name);
    let topic = TypecastTopic::find(Id::new(topic.id.into_inner()))
        .on(&tx)
        .await
        .unwrap();
    check("L1681", &topic.author_name.map(|name| name.0));
}
