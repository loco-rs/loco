//! `type/time_test.rb`. `Type::Time` is `loco_orm::types::cast::time` (text to a time of day).
use loco_orm::types::cast;
use loco_orm_conformance::prelude::*;

/// A Ruby class in the trace: `{"__class": name}`.
struct Class(&'static str);
impl Ser for Class {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

#[tokio::test]
async fn type__time__test_serialize_cast_value_is_equivalent_to_serialize_after_cast() {
    let _cx = Cx::new(&[]).await;
    // `type.cast("1999-12-31T12:34:56.789-10:00")` and `serialize(value)`: a time of day (L31 is
    // recorded opaque); the class of a serialized value is `Type::Time::Value`, of nil `NilClass`.
    let value = cast::time("1999-12-31T12:34:56.789-10:00");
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
