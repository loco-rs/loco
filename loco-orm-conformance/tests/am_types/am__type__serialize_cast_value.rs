//! `type/serialize_cast_value_test.rb`. A write takes the value the model holds, already cast, through
//! `try_serialize`, which is `serialize` unless the type says more.

use loco_orm::types::{AttributeInput, AttributeType, StringAttr};
use loco_orm_conformance::prelude::*;

struct DoesNotIncludeModule;

impl AttributeType for DoesNotIncludeModule {
    type Value = String;
    type Db = String;
    fn cast(input: AttributeInput) -> loco_orm::Result<Option<String>> {
        StringAttr::<0>::cast(input)
    }
    fn deserialize(db: String) -> String {
        db
    }
    fn serialize(value: &String) -> String {
        format!("serialize({value})")
    }
}

struct IncludesModule;

impl AttributeType for IncludesModule {
    type Value = String;
    type Db = String;
    fn cast(input: AttributeInput) -> loco_orm::Result<Option<String>> {
        StringAttr::<0>::cast(input)
    }
    fn deserialize(db: String) -> String {
        db
    }
    fn serialize(value: &String) -> String {
        format!("serialize({value})")
    }
    fn try_serialize(value: &String) -> Result<String, String> {
        Ok(format!("serialize_cast_value({value})"))
    }
}

/// The value a write binds for `foo`.
fn written<T: AttributeType<Value = String, Db = String>>() -> String {
    T::try_serialize(&"foo".to_owned()).unwrap()
}

#[tokio::test]
async fn am__type__serialize_cast_value__test_uses_serialize_when_a_class_does_not_include_serializecastvalue(
) {
    let _cx = Cx::active_model().await;
    check("L79", &written::<DoesNotIncludeModule>());
}

#[tokio::test]
async fn am__type__serialize_cast_value__test_uses_serialize_cast_value_when_a_class_includes_serializecastvalue(
) {
    let _cx = Cx::active_model().await;
    check("L79", &written::<IncludesModule>());
}
