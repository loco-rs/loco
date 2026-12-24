//! `attribute_registration_test.rb`: `loco_orm::attributes::AttributeRegistration`.
#![allow(
    clippy::unnecessary_wraps,
    reason = "the callback or column type gives the signature"
)]
use std::sync::{Arc, LazyLock};

use loco_orm::attributes::{AttributeRegistration, AttributeSet, Value as AnyValue, ValueType};
use loco_orm::types::registry::{Options, TypeRegistry};
use loco_orm::types::AttributeInput;
use loco_orm_conformance::oracle::{check_ivar_keys, check_passes};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

use super::am__attribute::json_of;

type Type = Arc<dyn ValueType>;

/// `MyType`, a `Type::Value` with a precision.
#[derive(Debug)]
struct MyType {
    precision: Option<u32>,
}

impl ValueType for MyType {
    fn precision(&self) -> Option<u32> {
        self.precision
    }
}

static TYPE_1: LazyLock<Type> = LazyLock::new(|| Arc::new(MyType { precision: Some(1) }));
static TYPE_2: LazyLock<Type> = LazyLock::new(|| Arc::new(MyType { precision: Some(2) }));

/// `Type.lookup(MyType.name.to_sym, **options)`.
fn lookup_my_type(options: &[(&str, &str)]) -> Type {
    let mut types = TypeRegistry::<Type>::new();
    types.register("my_type", Options::default(), |args| {
        let precision = args.iter().find_map(|arg| arg.strip_prefix("precision="));
        Arc::new(MyType {
            precision: precision.map(|p| p.parse().unwrap()),
        })
    });
    types.lookup_kw("my_type", &[], options, None).unwrap()
}

/// `MyDecorator`.
#[derive(Debug)]
struct MyDecorator {
    name: String,
    cast_type: Type,
}

impl ValueType for MyDecorator {
    fn cast(&self, input: AttributeInput) -> loco_orm::Result<AttributeInput> {
        self.cast_type.cast(input)
    }
    fn precision(&self) -> Option<u32> {
        self.cast_type.precision()
    }
}

/// `MyDecorator.new(name, type)`.
fn decorate(name: &str, cast_type: &Type) -> Option<Type> {
    Some(Arc::new(MyDecorator {
        name: name.to_owned(),
        cast_type: Arc::clone(cast_type),
    }))
}

/// A `MyDecorator`, or nothing when the type is another one.
fn decorator(ty: &Type) -> Option<&MyDecorator> {
    ty.downcast_ref()
}

/// `class_with { .. }`.
fn class_with(declare: impl FnOnce(&AttributeRegistration)) -> AttributeRegistration {
    let class = AttributeRegistration::new();
    declare(&class);
    class
}

/// `class_with(parent) { .. }`.
fn child_with(
    parent: &AttributeRegistration,
    declare: impl FnOnce(&AttributeRegistration),
) -> AttributeRegistration {
    let class = parent.inherit();
    declare(&class);
    class
}

/// `attributes[name].type`.
fn type_of(attributes: &AttributeSet, name: &str) -> Type {
    Arc::clone(attributes.attribute(name).value_type())
}

/// `klass._default_attributes[name].type`.
fn default_type(class: &AttributeRegistration, name: &str) -> Type {
    type_of(&class.default_attributes(), name)
}

/// `klass._default_attributes[name].value`.
fn default_value(class: &AttributeRegistration, name: &str) -> Value {
    json_of(class.default_attributes().fetch_value(name).unwrap())
}

/// `assert_same`.
fn check_same(key: &str, expected: &Type, actual: &Type) {
    check_passes(key, Arc::ptr_eq(expected, actual));
}

/// `assert_equal Type::Value.new, type`.
fn check_default_type(key: &str, ty: &Type) {
    let plain = (ty.precision(), ty.scale(), ty.limit()) == (None, None, None);
    let class = match ty.downcast_ref::<AnyValue>() {
        Some(_) => "ActiveModel::Type::Value",
        None => &format!("{ty:?}"),
    };
    check(key, &plain.then(|| json!({ "__type": class })));
}

/// The names in `klass._default_attributes`, and whether it says it holds `name`: another answer than
/// `held` leaves no names to compare.
fn check_names(key: &str, class: &AttributeRegistration, name: &str, held: bool) {
    let defaults = class.default_attributes();
    let mut names = defaults.keys();
    names.retain(|_| defaults.contains_key(name) == held);
    check_ivar_keys(key, "@attributes", &names);
}

/// `assert_includes klass._default_attributes, name`.
fn check_includes(key: &str, class: &AttributeRegistration, name: &str) {
    check_names(key, class, name, true);
}

/// `assert_not_includes klass._default_attributes, name`.
fn check_not_includes(key: &str, class: &AttributeRegistration, name: &str) {
    check_names(key, class, name, false);
}

#[tokio::test]
async fn am__attribute_registration__test_attributes_can_be_registered() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    check_same("L25", &TYPE_1, &default_type(&class, "foo"));
}

#[tokio::test]
async fn am__attribute_registration__test_the_default_type_is_used_when_type_is_omitted() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_untyped("foo");
    });
    check_default_type("L30", &default_type(&class, "foo"));
}

#[tokio::test]
async fn am__attribute_registration__test_type_is_resolved_when_specified_by_name() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", lookup_my_type(&[]));
    });
    let ty = default_type(&class, "foo");
    check_passes("L35", ty.downcast_ref::<MyType>().is_some());
}

#[tokio::test]
async fn am__attribute_registration__test_type_options_are_forwarded_when_type_is_specified_by_name(
) {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", lookup_my_type(&[("precision", "123")]));
    });
    check("L40", &default_type(&class, "foo").precision());
}

#[tokio::test]
async fn am__attribute_registration__test_default_value_can_be_specified() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
        c.default_value("foo", 123);
        c.attribute_shared("bar", TYPE_2.clone());
        c.default_value("bar", 456);
    });
    check_same("L50", &TYPE_1, &default_type(&class, "foo"));
    check("L51", &default_value(&class, "foo"));
    check_same("L52", &TYPE_2, &default_type(&class, "bar"));
    check("L53", &default_value(&class, "bar"));
}

#[tokio::test]
async fn am__attribute_registration__test_default_value_can_be_nil() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.default_value("foo", AttributeInput::Nil);
        c.attribute_untyped("bar");
    });
    let attributes = class.default_attributes();
    check_passes("L62", attributes.attribute("foo").came_from_user());
    check_passes("L63", !attributes.attribute("bar").came_from_user());
}

#[tokio::test]
async fn am__attribute_registration__test_attribute_types_reflects_registered_attribute_types() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    check_same("L68", &TYPE_1, class.attribute_types().get("foo"));
}

#[tokio::test]
async fn am__attribute_registration__test_attribute_types_returns_the_default_type_when_key_is_missing(
) {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    check_default_type("L73", class.attribute_types().get("bar"));
}

#[tokio::test]
async fn am__attribute_registration__test_type_for_attribute_returns_the_registered_attribute_type()
{
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    check_same("L78", &TYPE_1, &class.type_for_attribute("foo"));
    check_same("L79", &TYPE_1, &class.type_for_attribute("foo"));
}

#[tokio::test]
async fn am__attribute_registration__test_type_for_attribute_returns_the_default_type_when_an_unregistered_attribute_is_specified(
) {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    check_default_type("L84", &class.type_for_attribute("bar"));
}

#[tokio::test]
async fn am__attribute_registration__test_new_attributes_can_be_registered_at_any_time() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    check_includes("L89", &class, "foo");
    check_not_includes("L90", &class, "bar");
    check_same("L91", &TYPE_1, class.attribute_types().get("foo"));

    class.attribute_shared("bar", TYPE_2.clone());
    check_includes("L94", &class, "foo");
    check_includes("L95", &class, "bar");
    check_same("L96", &TYPE_1, class.attribute_types().get("foo"));
    check_same("L97", &TYPE_2, class.attribute_types().get("bar"));
}

#[tokio::test]
async fn am__attribute_registration__test_attributes_are_inherited() {
    let _cx = Cx::active_model().await;
    let parent = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
        c.default_value("foo", 123);
    });
    let child = parent.inherit();
    check_same(
        "L107",
        &default_type(&parent, "foo"),
        &default_type(&child, "foo"),
    );
    // 123 is an integer: the same one is an equal one.
    check("L108", &default_value(&child, "foo"));
}

#[tokio::test]
async fn am__attribute_registration__test_subclass_attributes_do_not_affect_superclass() {
    let _cx = Cx::active_model().await;
    let parent = class_with(|c| {
        c.attribute_untyped("foo");
    });
    let child = child_with(&parent, |c| {
        c.attribute_untyped("bar");
    });
    check_not_includes("L115", &parent, "bar");
    check_includes("L116", &child, "bar");
}

#[tokio::test]
async fn am__attribute_registration__test_new_superclass_attributes_are_inherited_even_after_subclass_attributes_are_registered(
) {
    let _cx = Cx::active_model().await;
    let parent = class_with(|c| {
        c.attribute_untyped("foo");
    });
    let child = child_with(&parent, |c| {
        c.attribute_untyped("bar");
    });
    parent.attribute_untyped("qux");
    check_includes("L124", &child, "qux");
}

#[tokio::test]
async fn am__attribute_registration__test_new_superclass_attributes_do_not_override_subclass_attributes(
) {
    let _cx = Cx::active_model().await;
    let parent = class_with(|c| {
        c.attribute_untyped("bar");
    });
    let child = child_with(&parent, |c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    parent.attribute_shared("foo", TYPE_2.clone());
    check_same("L132", &TYPE_1, &default_type(&child, "foo"));
}

#[tokio::test]
async fn am__attribute_registration__test_superclass_attributes_can_be_overridden() {
    let _cx = Cx::active_model().await;
    let parent = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    let child = child_with(&parent, |c| {
        c.attribute_shared("foo", TYPE_2.clone());
    });
    check_same("L139", &TYPE_2, &default_type(&child, "foo"));
    check_same("L140", &TYPE_1, &default_type(&parent, "foo"));
}

#[tokio::test]
async fn am__attribute_registration__test_superclass_default_values_can_be_overridden() {
    let _cx = Cx::active_model().await;
    let parent = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
        c.default_value("foo", 123);
        c.attribute_shared("bar", TYPE_2.clone());
    });
    let child = child_with(&parent, |c| {
        c.default_value("foo", 456);
        c.default_value("bar", 789);
    });
    check_same("L154", &TYPE_1, &default_type(&child, "foo"));
    check_same("L155", &TYPE_2, &default_type(&child, "bar"));
    check("L156", &default_value(&child, "foo"));
    check("L157", &default_value(&child, "bar"));
    check("L158", &default_value(&parent, "foo"));
    check("L159", &default_value(&parent, "bar"));
}

#[tokio::test]
async fn am__attribute_registration__test_decorate_attributes_decorates_specified_attributes() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
        c.attribute_shared("bar", TYPE_2.clone());
        c.attribute_shared("qux", TYPE_2.clone());
        c.decorate_attributes(Some(&["foo", "bar"]), decorate);
    });
    let (foo, bar) = (default_type(&class, "foo"), default_type(&class, "bar"));
    check_passes("L170", decorator(&foo).is_some());
    check("L171", &decorator(&foo).unwrap().name);
    check_same("L172", &TYPE_1, &decorator(&foo).unwrap().cast_type);
    check_passes("L174", decorator(&bar).is_some());
    check("L175", &decorator(&bar).unwrap().name);
    check_same("L176", &TYPE_2, &decorator(&bar).unwrap().cast_type);
    check_same("L178", &TYPE_2, &default_type(&class, "qux"));
}

#[tokio::test]
async fn am__attribute_registration__test_decorate_attributes_decorates_all_attributes_when_none_are_specified(
) {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
        c.attribute_shared("bar", TYPE_2.clone());
        c.decorate_attributes(None, decorate);
    });
    let (foo, bar) = (default_type(&class, "foo"), default_type(&class, "bar"));
    check_same("L188", &TYPE_1, &decorator(&foo).unwrap().cast_type);
    check_same("L189", &TYPE_2, &decorator(&bar).unwrap().cast_type);
}

#[tokio::test]
async fn am__attribute_registration__test_decorate_attributes_supports_conditional_decoration() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
        c.attribute_shared("bar", TYPE_2.clone());
        c.decorate_attributes(None, |name, ty| {
            name.contains("oo").then(|| decorate(name, ty)).flatten()
        });
    });
    let foo = default_type(&class, "foo");
    check_same("L199", &TYPE_1, &decorator(&foo).unwrap().cast_type);
    check_same("L200", &TYPE_2, &default_type(&class, "bar"));
}

#[tokio::test]
async fn am__attribute_registration__test_decorate_attributes_stacks_decorators() {
    let _cx = Cx::active_model().await;
    let class = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
        c.decorate_attributes(None, |name, ty| decorate(&format!("{name}1"), ty));
        c.decorate_attributes(None, |name, ty| decorate(&format!("{name}2"), ty));
    });
    let foo = default_type(&class, "foo");
    check_passes("L210", decorator(&foo).is_some());
    let outer = decorator(&foo).unwrap();
    check("L211", &outer.name);
    check_passes("L213", decorator(&outer.cast_type).is_some());
    let inner = decorator(&outer.cast_type).unwrap();
    check("L214", &inner.name);
    check_same("L216", &TYPE_1, &inner.cast_type);
}

#[tokio::test]
async fn am__attribute_registration__test_superclass_attribute_types_can_be_decorated() {
    let _cx = Cx::active_model().await;
    let parent = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    let child = child_with(&parent, |c| {
        c.decorate_attributes(None, decorate);
    });
    let foo = default_type(&child, "foo");
    check_passes("L228", decorator(&foo).is_some());
    check_same("L229", &TYPE_1, &decorator(&foo).unwrap().cast_type);
    check_same("L230", &TYPE_1, &default_type(&parent, "foo"));
}

#[tokio::test]
async fn am__attribute_registration__test_re_registering_an_attribute_overrides_previous_decorators(
) {
    let _cx = Cx::active_model().await;
    let parent = class_with(|c| {
        c.attribute_shared("foo", TYPE_1.clone());
        c.decorate_attributes(None, decorate);
    });
    let child = child_with(&parent, |c| {
        c.attribute_shared("foo", TYPE_1.clone());
    });
    check_same("L243", &TYPE_1, &default_type(&child, "foo"));
}
