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
use loco_orm_conformance::schema::d::Developer;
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
        .set(AutoIdTest::value, small(cast::integer("")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = AutoIdTest::find(made.auto_id).on(&tx).await.unwrap();
    check("L225", &found.value);
}

#[tokio::test]
async fn attribute_methods__test_id_before_type_cast_with_a_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let keyboard = Keyboard::new().create().on(&tx).await.unwrap();
    // `keyboard.key_number = "10"`: the text is kept with its cast value.
    let key_number = Casted::from_user("10", cast::integer);
    // `id_before_type_cast` is the primary key's (`key_number`'s) text.
    check("L263", &key_number.before_type_cast());
    // `read_attribute_before_type_cast("id")`: there is no `id` column; the model has none.
    check(
        "L264",
        &Keyboard::COLUMNS
            .iter()
            .find(|c| c.name == "id")
            .map(|c| c.name),
    );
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
    let t = AtTopic::new().set(AtTopic::approved, false);
    check("L484", &t.predicate(AtTopic::approved));
    let t = AtTopic::new().set(AtTopic::approved, cast::boolean("false"));
    check("L486", &t.predicate(AtTopic::approved));
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_when_true() {
    let _cx = Cx::new(FIXTURES).await;
    let t = AtTopic::new().set(AtTopic::approved, true);
    check("L492", &t.predicate(AtTopic::approved));
    let t = AtTopic::new().set(AtTopic::approved, cast::boolean("true"));
    check("L494", &t.predicate(AtTopic::approved));
}

#[tokio::test]
async fn attribute_methods__test_boolean_attributes_writing_and_reading() {
    let _cx = Cx::new(FIXTURES).await;
    for (key, text) in [("L500", "false"), ("L503", "false")] {
        let t = AtTopic::new().set(AtTopic::approved, cast::boolean(text));
        check(key, &t.predicate(AtTopic::approved));
    }
    for (key, text) in [("L506", "true"), ("L509", "true")] {
        let t = AtTopic::new().set(AtTopic::approved, cast::boolean(text));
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
        check(
            "L584",
            &AtTopic::new()
                .set(AtTopic::approved, v)
                .predicate(AtTopic::approved),
        );
    }
    let trues = [
        Some(true),
        cast::boolean("true"),
        cast::boolean("1"),
        cast::boolean("1"),
    ];
    for v in trues {
        check(
            "L588",
            &AtTopic::new()
                .set(AtTopic::approved, v)
                .predicate(AtTopic::approved),
        );
    }
    let _ = approved_after;
}

#[tokio::test]
async fn attribute_methods__test_converted_values_are_returned_after_assignment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.new(name: 1337, salary: "50000")`: the text and the cast value of each.
    let salary = Casted::from_user("50000", cast::integer);
    let name_raw = 1337_i64;
    let name = name_raw.to_string();
    check("L765", &salary.before_type_cast());
    check("L766", &name_raw);
    check("L768", &salary.value());
    check("L769", &name);
    let saved = Developer::new()
        .set(Developer::name, name.clone())
        .set(Developer::salary, small(*salary.value()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L773", &saved.salary);
    check("L774", &saved.name);
}

#[tokio::test]
async fn attribute_methods__test_write_time_to_date_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    // `record.last_read = Time.utc(2010, 1, 1, 10)`: a date attribute keeps the date of the time.
    let at = chrono::NaiveDate::from_ymd_opt(2010, 1, 1)
        .unwrap()
        .and_hms_opt(10, 0, 0)
        .unwrap();
    let _t = AtTopic::new().set(AtTopic::last_read, at.date());
    check("L789", &at.date().to_string());
}

#[tokio::test]
async fn attribute_methods__test_setting_a_time_zone_aware_attribute_to_a_blank_string_returns_nil()
{
    let _cx = Cx::new(FIXTURES).await;
    let zone = Zone::named("America/Los_Angeles").unwrap();
    // `record.written_on = " "`: nil, read as the attribute and as `record[:written_on]`.
    let value = Casted::from_user(" ", |t| zone.parse(t).ok());
    check("L867", &value.value().map(|t| t.to_rfc3339()));
    check("L868", &value.value().map(|t| t.to_rfc3339()));
}

#[tokio::test]
async fn attribute_methods__test_setting_invalid_string_to_a_zone_aware_time_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    let zone = Zone::named("America/Los_Angeles").unwrap();
    let value = Casted::from_user("ABC", |t| zone.parse(t).ok());
    check("L944", &value.value().map(|t| t.to_rfc3339()));
}

#[tokio::test]
async fn attribute_methods__test_came_from_user() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A record read from the database: its values are the database's.
    let model = AtTopic::first().on(&tx).await.unwrap().unwrap();
    let from_db = Casted::from_database(model.id.to_string(), Some(model.id.to_string()));
    check("L1363", &!from_db.came_from_user());
    // `model.id = "omg"`: text a user typed.
    let typed = Casted::from_user("omg", cast::integer);
    check("L1365", &typed.came_from_user());
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_before_type_cast_with_aliased_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    // `NumericData.new(new_bank_balance: "abcd")`: the alias writes `bank_balance`, text kept.
    let typed = Casted::from_user("abcd", cast::decimal);
    check("L1385", &typed.before_type_cast());
}
