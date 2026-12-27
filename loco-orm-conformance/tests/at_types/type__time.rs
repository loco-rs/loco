//! `type/time_test.rb`. `Type::Time` is `loco_orm::types::cast::time` (text to a time of day).
use chrono::NaiveDate;
use loco_orm::attributes::{Typed, ValueType};
use loco_orm::types::cast::{self, TimeAttr};
use loco_orm::types::AttributeInput;
use loco_orm_conformance::prelude::*;

/// A Ruby class in the trace: `{"__class": name}`.
struct Class(&'static str);
impl Ser for Class {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

/// `Type::Time::Value`: the moment it wraps.
struct TimeValue(NaiveDateTime);
impl Ser for TimeValue {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__object": "ActiveRecord::Type::Time::Value",
            "ivars": { "@delegate_dc_obj": self.0.ser() },
        })
    }
}

#[tokio::test]
async fn type__time__test_serialize_cast_value_is_equivalent_to_serialize_after_cast() {
    let _cx = Cx::new(&[]).await;
    // `Type::Time.new(precision: 1).cast("1999-12-31T12:34:56.789-10:00")`: the clock in UTC, cut to one digit.
    let ty = Typed::<TimeAttr<1>>::default();
    let value = ty.cast("1999-12-31T12:34:56.789-10:00".into()).unwrap();
    // `serialize_cast_value` makes a `Type::Time::Value`: the clock on 2000-01-01. The value here is a time without
    // that wrapper, which is all that is not checked.
    let on_day_one = |input: &AttributeInput| match input {
        AttributeInput::Text(time) => Some(TimeValue(
            NaiveDate::from_ymd_opt(2000, 1, 1)?.and_time(time.parse().ok()?),
        )),
        _ => None,
    };
    let class = |input: &AttributeInput| {
        Class(match input {
            AttributeInput::Nil => "NilClass",
            _ => "ActiveRecord::Type::Time::Value",
        })
    };
    let serialized = ty.serialize_cast_value(value.clone()).unwrap();
    let same = serialized == ty.serialize_value(value).unwrap();
    check("L31", &same.then(|| on_day_one(&serialized)));
    check("L32", &class(&serialized));
    check(
        "L33",
        &class(&ty.serialize_cast_value(AttributeInput::Nil).unwrap()),
    );
}
