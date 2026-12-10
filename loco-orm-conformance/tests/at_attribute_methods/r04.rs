//! `attribute_methods_test.rb`, the rows that were `na(R04)` "runtime coercion" (unit XN, D3302):
//! Rails casts what an attribute is assigned; loco-orm's setters are typed, so the cast is the
//! step before: `loco_orm::types::cast` (text to integer / boolean / date / time, Rails' rules),
//! `Casted` (the text kept as `x_before_type_cast`, `x_came_from_user?`) and `rails_time::Zone`.
use loco_orm::rails_time::Zone;
use loco_orm::types::cast::{self, Casted};
use loco_orm::Attribute;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::a::AutoIdTest;
use loco_orm_conformance::schema::k::Keyboard;

use crate::models::AtTopic;

const FIXTURES: &[&str] = &["topics", "developers", "companies"];

fn small(v: Option<i64>) -> Option<i32> {
    v.and_then(|n| i32::try_from(n).ok())
}

#[tokio::test]
async fn attribute_methods__test_integers_as_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `AutoId.create(value: "")`: a blank string casts to nil.
    let made = AutoIdTest::new()
        .value(small(cast::integer("")))
        .create(&tx)
        .await
        .unwrap();
    let found = AutoIdTest::find(made.auto_id, &tx).await.unwrap();
    check("L225", &found.value);
}

#[tokio::test]
async fn attribute_methods__test_id_before_type_cast_with_a_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let keyboard = Keyboard::new().create(&tx).await.unwrap();
    // `keyboard.key_number = "10"`: the text is kept with its cast value.
    let key_number = Casted::from_user("10", cast::integer);
    // `id_before_type_cast` is the primary key's (`key_number`'s) text.
    check("L263", &key_number.before_type_cast());
    // `read_attribute_before_type_cast("id")`: there is no `id` column; the model has none.
    check("L264", &Keyboard::COLUMNS.iter().find(|c| c.name == "id").map(|c| c.name));
    check("L265", &key_number.before_type_cast());
    check("L266", &key_number.before_type_cast());
    let _ = keyboard;
}

#[tokio::test]
async fn attribute_methods__test_read_attributes_before_type_cast() {
    let _cx = Cx::new(FIXTURES).await;
    // `Category.new(name: "Test category", type: nil)`: the attributes as assigned, nil for the rest.
    let name = Casted::<String>::from_user("Test category", |t| Some(t.to_owned()));
    let attrs = serde_json::json!({
        "name": name.before_type_cast(),
        "id": serde_json::Value::Null,
        "type": serde_json::Value::Null,
        "categorizations_count": serde_json::Value::Null,
    });
    check("L287", &attrs);
}

#[tokio::test]
async fn attribute_methods__test_read_attributes_before_type_cast_on_a_datetime() {
    let _cx = Cx::new(FIXTURES).await;
    let zone = Zone::named("America/Los_Angeles").unwrap();
    // `record.written_on = "345643456"`: not a time, so nil, with the text kept.
    let bad = Casted::from_user("345643456", |t| zone.parse(t).ok());
    check("L302", &bad.before_type_cast());
    check("L303", &bad.value().map(|t| t.to_rfc3339()));
    let good = Casted::from_user("2009-10-11 12:13:14", |t| zone.parse(t).ok());
    check("L306", &good.before_type_cast());
    check(
        "L307",
        &good
            .value()
            .map(|t| t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()),
    );
    check("L308", &zone.name());
}

fn approved_after(values: &[&str]) -> Vec<bool> {
    values
        .iter()
        .map(|v| cast::boolean(v).unwrap_or(false))
        .collect()
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_when_false() {
    let _cx = Cx::new(FIXTURES).await;
    // `topic.approved = false; ... = "false"`, each read through `approved?`.
    let t = AtTopic::new().approved(false);
    check("L484", &t.predicate(AtTopic::approved));
    let t = AtTopic::new().approved(cast::boolean("false"));
    check("L486", &t.predicate(AtTopic::approved));
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_when_true() {
    let _cx = Cx::new(FIXTURES).await;
    let t = AtTopic::new().approved(true);
    check("L492", &t.predicate(AtTopic::approved));
    let t = AtTopic::new().approved(cast::boolean("true"));
    check("L494", &t.predicate(AtTopic::approved));
}

#[tokio::test]
async fn attribute_methods__test_boolean_attributes_writing_and_reading() {
    let _cx = Cx::new(FIXTURES).await;
    for (key, text) in [("L500", "false"), ("L503", "false")] {
        let t = AtTopic::new().approved(cast::boolean(text));
        check(key, &t.predicate(AtTopic::approved));
    }
    for (key, text) in [("L506", "true"), ("L509", "true")] {
        let t = AtTopic::new().approved(cast::boolean(text));
        check(key, &t.predicate(AtTopic::approved));
    }
}

#[tokio::test]
async fn attribute_methods__test_boolean_attribute_predicate() {
    let _cx = Cx::new(FIXTURES).await;
    // `[nil, "", false, "false", "f", 0]` are all false; `[true, "true", "1", 1]` all true.
    let falses: Vec<Option<bool>> = vec![
        None,
        cast::boolean(""),
        Some(false),
        cast::boolean("false"),
        cast::boolean("f"),
        cast::boolean("0"),
    ];
    for v in falses {
        check("L584", &AtTopic::new().approved(v).predicate(AtTopic::approved));
    }
    let trues = [Some(true), cast::boolean("true"), cast::boolean("1"), cast::boolean("1")];
    for v in trues {
        check("L588", &AtTopic::new().approved(v).predicate(AtTopic::approved));
    }
    let _ = approved_after;
}
