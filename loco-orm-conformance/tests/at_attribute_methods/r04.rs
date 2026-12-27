//! `attribute_methods_test.rb`, the rows that were `na(R04)` "runtime coercion" (unit XN, D3302):
//! Rails casts what an attribute is assigned; loco-orm's setters are typed, so the cast is the
//! step before: `loco_orm::types::cast` (text to integer / boolean / date / time, Rails' rules).
//! The value as it was given (`x_before_type_cast`, `x_came_from_user?`) is kept by an
//! `AttributeSet`: attributes declared by name and type, assigned and read by name.
use loco_orm::attributes::{AttributeRegistration, AttributeSet, Typed, ValueType};
use loco_orm::types::cast::{self, Casted, DateAttr, ExactDecimalAttr};
use loco_orm::types::{Attr, AttributeInput, IntegerAttr, StringAttr};
use loco_orm::zone::{with_zone, TimeWithZone, TimeZone, ZonedAttr, ZonedTimeAttr};
use loco_orm::Attribute;
use loco_orm_conformance::oracle::{check_passes, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::a::AutoIdTest;
use loco_orm_conformance::schema::c::Category;
use loco_orm_conformance::schema::d::Developer;
use loco_orm_conformance::schema::k::Keyboard;

use crate::models::AtTopic;
use crate::zone::ZoneTopic;

const FIXTURES: &[&str] = &["topics", "developers", "companies"];

/// `Time.zone` of the `in_time_zone` rows.
fn pacific() -> TimeZone {
    TimeZone::named("Pacific Time (US & Canada)").unwrap()
}

/// A new record's attributes: `types` declared on the model, none assigned yet.
fn attributes(types: AttributeRegistration) -> AttributeSet {
    types.default_attributes()
}

/// One declared attribute.
fn declared(name: &str, ty: impl ValueType) -> AttributeRegistration {
    let types = AttributeRegistration::new();
    types.attribute(name, ty);
    types
}

/// `record.read_attribute_before_type_cast(name)`: nil for a name the record does not have.
fn before_type_cast(record: &AttributeSet, name: &str) -> Option<serde_json::Value> {
    match record.attribute(name).value_before_type_cast() {
        AttributeInput::Nil => None,
        AttributeInput::Text(text) => Some(text.clone().into()),
        other => panic!("{name}: {other:?}"),
    }
}

/// `record[name]` of a zone-aware attribute.
fn moment(record: &AttributeSet, name: &str) -> Option<TimeWithZone> {
    Attr::<ZonedAttr>::cast(record.fetch_value(name).unwrap().clone())
        .unwrap()
        .map(|value| value.0)
}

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
    let stored = Keyboard::new().create().on(&tx).await.unwrap();
    let mut keyboard = attributes(declared("key_number", Typed::<IntegerAttr<i64>>::new()));
    keyboard
        .write_from_database("key_number", stored.key_number)
        .unwrap();
    // `keyboard.key_number = "10"`: the text is kept beside its cast value.
    keyboard.write_from_user("key_number", "10").unwrap();
    // `id_before_type_cast` reads the primary key, whatever its name.
    let key = <Keyboard as loco_orm::__private::Model>::SINGLE_KEY.unwrap();
    check("L263", &before_type_cast(&keyboard, key));
    check("L264", &before_type_cast(&keyboard, "id"));
    check("L265", &before_type_cast(&keyboard, "key_number"));
    // The same attribute, by symbol in Rails.
    check("L266", &before_type_cast(&keyboard, "key_number"));
}

#[tokio::test]
async fn attribute_methods__test_read_attributes_before_type_cast() {
    let _cx = Cx::new(FIXTURES).await;
    // `Category.new(name: "Test category", type: nil)`: every column, as given or nil.
    let types = AttributeRegistration::new();
    for name in Category::ATTRIBUTES {
        types.attribute(name, Typed::<StringAttr<{ usize::MAX }>>::new());
    }
    let mut category = attributes(types);
    category
        .assign([
            ("name", AttributeInput::from("Test category")),
            ("type", AttributeInput::Nil),
        ])
        .unwrap();
    let given: serde_json::Map<_, _> = category
        .values_before_type_cast()
        .into_iter()
        .map(|(name, _)| {
            let value = before_type_cast(&category, &name);
            (name, value.into())
        })
        .collect();
    check("L287", &serde_json::Value::Object(given));
}

#[tokio::test]
async fn attribute_methods__test_read_attributes_before_type_cast_on_a_datetime() {
    let _cx = Cx::new(FIXTURES).await;
    with_zone(pacific(), async {
        let mut record = attributes(declared("written_on", Typed::<ZonedAttr>::new()));
        // Not a time: nil, with the text kept.
        record.write_from_user("written_on", "345643456").unwrap();
        check("L302", &before_type_cast(&record, "written_on"));
        check("L303", &moment(&record, "written_on").map(|t| t.utc()));
        record
            .write_from_user("written_on", "2009-10-11 12:13:14")
            .unwrap();
        check("L306", &before_type_cast(&record, "written_on"));
        let written = moment(&record, "written_on");
        check("L307", &written.map(|t| t.utc()));
        check_passes(
            "L308",
            written.is_some_and(|t| {
                t.time_zone() == TimeZone::named("Pacific Time (US & Canada)").unwrap()
            }),
        );
    })
    .await;
}

fn approved_after(values: &[&str]) -> Vec<bool> {
    values
        .iter()
        .map(|v| cast::boolean(v).unwrap_or(false))
        .collect()
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_when_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AtTopic::find(Id::new(1)).on(&tx).await.unwrap();
    let change = topic.change().set(AtTopic::approved, false);
    check(
        "L484",
        &change.unsaved().unwrap().predicate(AtTopic::approved),
    );
    let change = change.set(AtTopic::approved, cast::boolean("false"));
    check(
        "L486",
        &change.unsaved().unwrap().predicate(AtTopic::approved),
    );
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_when_true() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = AtTopic::find(Id::new(1)).on(&tx).await.unwrap();
    let change = topic.change().set(AtTopic::approved, true);
    check(
        "L492",
        &change.unsaved().unwrap().predicate(AtTopic::approved),
    );
    let change = change.set(AtTopic::approved, cast::boolean("true"));
    check(
        "L494",
        &change.unsaved().unwrap().predicate(AtTopic::approved),
    );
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

/// `topics` with its `last_read` date assigned as Rails assigns it.
#[model(table_name = "topics")]
pub struct ReadTopic {
    pub id: Id<ReadTopic>,
    pub last_read: Option<Attr<DateAttr>>,
}

#[tokio::test]
async fn attribute_methods__test_write_time_to_date_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    with_zone(pacific(), async {
        // `record.last_read = Time.utc(2010, 1, 1, 10)`: the attribute keeps the day of the time.
        let at = chrono::NaiveDate::from_ymd_opt(2010, 1, 1)
            .unwrap()
            .and_hms_opt(10, 0, 0)
            .unwrap();
        let record = ReadTopic::new().set(ReadTopic::last_read, Attr::cast(at).unwrap());
        check(
            "L789",
            &record
                .attribute(ReadTopic::last_read)
                .map(|d| d.0.to_string()),
        );
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_setting_a_time_zone_aware_attribute_to_a_blank_string_returns_nil()
{
    let _cx = Cx::new(FIXTURES).await;
    with_zone(pacific(), async {
        // `record.written_on = " "`: nil, read as the attribute and as `record[:written_on]`.
        let typed = ZoneTopic::new().set(ZoneTopic::written_on, Attr::cast(" ").unwrap());
        check(
            "L867",
            &typed.attribute(ZoneTopic::written_on).map(|t| t.0.utc()),
        );
        let mut named = attributes(declared("written_on", Typed::<ZonedAttr>::new()));
        named.write_from_user("written_on", " ").unwrap();
        check("L868", &moment(&named, "written_on").map(|t| t.utc()));
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_setting_invalid_string_to_a_zone_aware_time_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    with_zone(pacific(), async {
        // `record.bonus_time = "ABC"` on the time-of-day attribute.
        let mut record = attributes(declared("bonus_time", Typed::<ZonedTimeAttr>::new()));
        record.write_from_user("bonus_time", "ABC").unwrap();
        check("L944", &moment(&record, "bonus_time").map(|t| t.utc()));
    })
    .await;
}

#[tokio::test]
async fn attribute_methods__test_came_from_user() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = AtTopic::first().on(&tx).await.unwrap().unwrap();
    let mut model = attributes(declared("id", Typed::<IntegerAttr<i64>>::new()));
    model.write_from_database("id", *first.id.get()).unwrap();
    check("L1363", &!model.attribute("id").came_from_user());
    model.write_from_user("id", "omg").unwrap();
    check("L1365", &model.attribute("id").came_from_user());
}

/// `NumericData`, `alias_attribute :new_bank_balance, :bank_balance`.
#[model(
    table_name = "numeric_data",
    alias_attribute(new_bank_balance = "bank_balance")
)]
pub struct AliasedNumericData {
    pub id: Id<AliasedNumericData>,
    #[column(decimal(10, 2))]
    pub bank_balance: Option<Decimal>,
}

#[tokio::test]
async fn attribute_methods__test_read_attribute_before_type_cast_with_aliased_attribute() {
    let _cx = Cx::new(FIXTURES).await;
    // `NumericData.new(new_bank_balance: "abcd")`: the alias writes and reads the column's attribute.
    let column = |name: &str| {
        <AliasedNumericData as loco_orm::__private::Model>::ALIASES
            .iter()
            .find_map(|(alias, column)| (*alias == name).then_some(*column))
            .unwrap()
    };
    let mut model = attributes(declared("bank_balance", Typed::<ExactDecimalAttr>::new()));
    model
        .write_from_user(column("new_bank_balance"), "abcd")
        .unwrap();
    check(
        "L1385",
        &before_type_cast(&model, column("new_bank_balance")),
    );
}
