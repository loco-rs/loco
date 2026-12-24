//! `attributes_test.rb`: attributes declared at run time (`loco_orm::attributes`).
use std::sync::Arc;

use loco_orm::attributes::{
    AttributeRegistration, AttributeSet, Typed, UserDefault, Value as AnyValue, ValueType,
};
use loco_orm::cast::{BooleanAttr, DateAttr, ExactDecimalAttr};
use loco_orm::types::registry::TypeRegistry;
use loco_orm::types::{AttributeInput, Date, IntegerAttr, StringAttr};
use loco_orm::write::tracked::AttributeMethods;
use loco_orm_conformance::oracle::{check_holds, check_passes};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

use super::am__attribute::json_of;

type Integer = Typed<IntegerAttr<i64>>;
type Text = Typed<StringAttr<{ usize::MAX }>>;
type Decimal = Typed<ExactDecimalAttr>;

/// `class ModelForAttributesTest`.
fn model() -> AttributeRegistration {
    let model = AttributeRegistration::new();
    model
        .attribute("integer_field", Integer::new())
        .attribute("string_field", Text::new())
        .attribute("decimal_field", Decimal::new())
        .attribute("string_with_default", Text::new())
        .default_value("string_with_default", "default string")
        .attribute("date_field", Typed::<DateAttr>::new())
        .default_value(
            "date_field",
            UserDefault::with(|| Date::from_ymd_opt(2016, 1, 1).into()),
        )
        .attribute("boolean_field", Typed::<BooleanAttr>::new());
    model
}

/// `class GrandchildModelForAttributesTest`.
fn grandchild() -> AttributeRegistration {
    let grandchild = model().inherit().inherit();
    grandchild
        .attribute("integer_field", Text::new())
        .default_value("string_field", "default string");
    grandchild
}

/// `klass.new(attributes)`.
fn new<const N: usize>(
    class: &AttributeRegistration,
    attributes: [(&str, AttributeInput); N],
) -> Result<AttributeSet> {
    let mut set = class.default_attributes();
    set.assign(attributes)?;
    Ok(set)
}

/// A value as the recorder writes it.
fn recorded(value: &AttributeInput) -> Value {
    match value {
        AttributeInput::Decimal(value) => value.ser(),
        AttributeInput::Date(value) => value.ser(),
        other => json_of(other),
    }
}

/// `data.name`.
fn read(data: &AttributeSet, name: &str) -> Value {
    recorded(data.fetch_value(name).unwrap())
}

fn is_string_type(class: &AttributeRegistration, name: &str) -> bool {
    class
        .attribute_types()
        .get(name)
        .downcast_ref::<Text>()
        .is_some()
}

/// `class ModelWithProxiedAttributeMethods`.
#[model(primary_key = none)]
struct Proxied {
    foo: Option<String>,
}

#[tokio::test]
async fn am__attributes__test_models_that_proxy_attributes_do_not_conflict_with_models_with_generated_methods(
) {
    let _cx = Cx::active_model().await;
    let generated = AttributeRegistration::new();
    generated.attribute_untyped("foo");
    let _ = generated.default_attributes();
    let methods = AttributeMethods::<Proxied>::new().suffix("=", Arc::new(|_, _| Value::Null));
    let assigned = methods.call(&Proxied { foo: None }, "foo=", &["foo".into()]);
    check_holds("L49", assigned.is_ok());
}

#[tokio::test]
async fn am__attributes__test_properties_assignment() {
    let _cx = Cx::active_model().await;
    let mut data = new(
        &model(),
        [
            ("integer_field", "2.3".into()),
            ("string_field", "Rails FTW".into()),
            ("decimal_field", "12.3".into()),
            ("boolean_field", "0".into()),
        ],
    )
    .unwrap();
    check("L62", &read(&data, "integer_field"));
    check("L63", &read(&data, "string_field"));
    check("L64", &read(&data, "decimal_field"));
    check("L65", &read(&data, "string_with_default"));
    check("L66", &read(&data, "date_field"));
    check("L67", &read(&data, "boolean_field"));
    data.write_from_user("integer_field", 10).unwrap();
    data.write_from_user("string_with_default", AttributeInput::Nil)
        .unwrap();
    data.write_from_user("boolean_field", "1").unwrap();
    check("L73", &read(&data, "integer_field"));
    check("L74", &read(&data, "string_with_default"));
    check("L75", &read(&data, "boolean_field"));
}

#[tokio::test]
async fn am__attributes__test_reading_attributes() {
    let _cx = Cx::active_model().await;
    let data = new(
        &model(),
        [
            ("integer_field", 1.1.into()),
            ("string_field", 1.1.into()),
            ("decimal_field", 1.1.into()),
            ("boolean_field", 1.1.into()),
        ],
    )
    .unwrap();
    let attributes: serde_json::Map<String, Value> = data
        .to_hash()
        .unwrap()
        .iter()
        .map(|(name, value)| (name.clone(), recorded(value)))
        .collect();
    check("L95", &Value::Object(attributes));
}

#[tokio::test]
async fn am__attributes__test_reading_attribute_names() {
    let _cx = Cx::active_model().await;
    let names: Vec<String> = model()
        .attribute_types()
        .keys()
        .map(str::to_owned)
        .collect();
    check("L108", &names);
    check("L109", &model().default_attributes().keys());
}

#[tokio::test]
async fn am__attributes__test_nonexistent_attribute() {
    let _cx = Cx::active_model().await;
    check_err(
        "L113",
        &new(&model(), [("nonexistent", "nonexistent".into())]).map(|_| ()),
    );
}

#[tokio::test]
async fn am__attributes__test_children_inherit_attributes() {
    let _cx = Cx::active_model().await;
    let data = new(&model().inherit(), [("integer_field", "4.4".into())]).unwrap();
    check("L121", &read(&data, "integer_field"));
}

#[tokio::test]
async fn am__attributes__test_children_can_override_parents() {
    let _cx = Cx::active_model().await;
    let class = grandchild();
    check_passes("L127", is_string_type(&class, "integer_field"));
    check_passes("L128", is_string_type(&class, "string_field"));
    let data = new(&class, [("integer_field", "4.4".into())]).unwrap();
    check("L132", &read(&data, "integer_field"));
    check("L133", &read(&data, "string_field"));
}

#[tokio::test]
async fn am__attributes__test_attributes_can_be_dup_ed() {
    let _cx = Cx::active_model().await;
    let mut data = model().default_attributes();
    data.write_from_user("integer_field", 1).unwrap();
    let mut duped = data.clone();
    check("L151", &read(&data, "integer_field"));
    check("L152", &read(&duped, "integer_field"));
    duped.write_from_user("integer_field", 2).unwrap();
    check("L156", &read(&data, "integer_field"));
    check("L157", &read(&duped, "integer_field"));
}

#[tokio::test]
async fn am__attributes__test_unknown_type_error_is_raised() {
    let _cx = Cx::active_model().await;
    // A type is a value of a Rust type; one named by a string comes from a registry.
    let types = TypeRegistry::<Arc<dyn ValueType>>::new();
    let class = model();
    let declared = types.lookup("unknown", &[], None).map(|ty| {
        class.attribute_shared("foo", ty);
    });
    check_err("L174", &declared);
}

#[tokio::test]
async fn am__attributes__test_type_for_attribute_supports_attribute_aliases() {
    let _cx = Cx::active_model().await;
    let with_alias = model().inherit();
    with_alias.alias_attribute("integer_field", "x");
    let of_integer_field = with_alias.type_for_attribute("integer_field");
    let of_x = with_alias.type_for_attribute("x");
    let same = of_integer_field.equals(&*of_x);
    let class = match of_x.downcast_ref::<AnyValue>() {
        Some(_) => "ActiveModel::Type::Value",
        None => &format!("{of_x:?}"),
    };
    check("L184", &same.then(|| json!({ "__type": class })));
}
