//! `type/time_test.rb`. `Type::Time` is `loco_orm::types::cast::time` (text to a time of day).
use loco_orm::types::{cast, Precision as _};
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
    // `Type::Time.new(precision: 1).cast("1999-12-31T12:34:56.789-10:00")`: the clock on
    // 2000-01-01 in UTC, cut to one digit; the class of a serialized nil is `NilClass`.
    let value = cast::time_on_day_one("1999-12-31T12:34:56.789-10:00").map(|t| t.truncated(1));
    check("L31", &value.map(TimeValue));
    check(
        "L32",
        &value.map(|_| Class("ActiveRecord::Type::Time::Value")),
    );
    let nil = cast::time("");
    check(
        "L33",
        &Class(if nil.is_none() {
            "NilClass"
        } else {
            "ActiveRecord::Type::Time::Value"
        }),
    );
}
