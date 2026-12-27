//! Attributes whose types are known at run time (`loco_orm::attributes`).

use std::sync::Arc;

use loco_orm::attributes::{
    Attribute, AttributeRegistration, AttributeSet, AttributeTypes, Builder, Typed, UserDefault,
    Value, ValueType,
};
use loco_orm::types::{AttributeInput, FloatAttr, IntegerAttr, StringAttr};
use loco_orm::{Error, Result};

type Integer = Typed<IntegerAttr<i64>>;
type Text = Typed<StringAttr<{ usize::MAX }>>;

fn int(n: i64) -> AttributeInput {
    n.into()
}

fn set() -> AttributeSet {
    let types = AttributeTypes::new()
        .with("age", Integer::new())
        .with("name", Text::new());
    Builder::new(types).build_from_database([("age", "41")], &AttributeTypes::new())
}

#[test]
fn a_set_casts_tracks_and_forgets() {
    let mut set = set();
    assert_eq!(set.keys(), ["age"]);
    assert!(set.accessed().is_empty());
    assert_eq!(set.fetch_value("age").unwrap(), &int(41));
    assert!(!set.attribute("age").changed().unwrap());
    set.write_from_user("age", "42").unwrap();
    assert!(set.attribute("age").changed().unwrap());
    assert_eq!(set.attribute("age").original_value().unwrap(), int(41));
    let forgotten = set.attribute("age").forgetting_assignment().unwrap();
    assert!(!forgotten.changed().unwrap());
    assert_eq!(forgotten.value().unwrap(), &int(42));
    // An attribute that was not loaded is changed by any assignment, even of nil.
    set.write_from_user("name", None::<String>).unwrap();
    assert!(set.attribute("name").changed().unwrap());
    assert!(matches!(
        set.write_from_user("wibble", 1),
        Err(Error::UnknownAttribute { name, .. }) if name == "wibble"
    ));
}

#[test]
fn a_change_in_place_is_a_change_and_survives_a_new_type() {
    let mut text = Attribute::from_database("n", "1", Arc::new(Text::new()));
    let copy = text.clone();
    let AttributeInput::Text(value) = text.value_mut().unwrap() else {
        panic!("a text");
    };
    value.push('2');
    assert!(text.changed_in_place().unwrap());
    assert!(!copy.changed().unwrap());
    assert_eq!(text.value_for_database().unwrap(), "12".into());
    let number = text.with_type(Arc::new(Integer::new())).unwrap();
    assert_eq!(number.value().unwrap(), &int(12));
    assert!(number.changed().unwrap());
}

#[test]
fn nan_over_nan_is_no_change() {
    let float = Attribute::from_database("f", f64::NAN, Arc::new(Typed::<FloatAttr>::new()));
    let again = float.with_value_from_user(f64::NAN).unwrap();
    assert!(!again.changed().unwrap());
    assert!(float.with_value_from_user(1.0).unwrap().changed().unwrap());
}

#[test]
fn infinity_is_nil_for_an_integer() {
    let n = Attribute::from_user("n", f64::INFINITY, Arc::new(Integer::new()));
    assert_eq!(n.value().unwrap(), &AttributeInput::Nil);
}

#[derive(Debug)]
struct Refuses;

impl ValueType for Refuses {
    fn cast(&self, _: AttributeInput) -> Result<AttributeInput> {
        Err(Error::ValueOutOfRange {
            column: None,
            message: "no value fits".to_owned(),
        })
    }
}

#[test]
fn a_type_error_comes_from_the_read() {
    let n = Attribute::from_user("n", 1, Arc::new(Refuses));
    assert!(matches!(n.value(), Err(Error::ValueOutOfRange { .. })));
}

#[derive(Debug)]
struct Shout(Arc<dyn ValueType>);

impl ValueType for Shout {
    fn cast(&self, input: AttributeInput) -> Result<AttributeInput> {
        Ok(match self.0.cast(input)? {
            AttributeInput::Text(t) => t.to_uppercase().into(),
            other => other,
        })
    }
}

#[test]
fn a_registration_is_inherited_decorated_and_defaulted() {
    let parent = AttributeRegistration::new();
    parent.attribute("name", Text::new());
    parent.default_value("name", "ann");
    let child = parent.inherit();
    child.decorate_attributes(None, |_, ty| Some(Arc::new(Shout(Arc::clone(ty)))));
    child
        .attribute("n", Integer::new())
        .default_value("n", UserDefault::with(|| "7".into()));
    parent.attribute_untyped("late");

    let defaults = child.default_attributes();
    assert_eq!(defaults.keys(), ["name", "late", "n"]);
    assert_eq!(defaults.fetch_value("name").unwrap(), &"ANN".into());
    assert_eq!(defaults.fetch_value("n").unwrap(), &int(7));
    assert_eq!(
        parent.default_attributes().fetch_value("name").unwrap(),
        &"ann".into()
    );
    assert!(child
        .type_for_attribute("name")
        .downcast_ref::<Shout>()
        .is_some());
    assert!(parent
        .type_for_attribute("nope")
        .downcast_ref::<Value>()
        .is_some());
}

#[test]
fn assign_writes_pairs_until_an_unknown_name() {
    let form = AttributeRegistration::new();
    form.attribute("seats", Typed::<IntegerAttr<i64>>::new())
        .alias_attribute("places", "seats");
    let mut set = form.default_attributes();
    set.assign(std::collections::HashMap::from([("seats", "4")]))
        .unwrap();
    assert_eq!(set.fetch_value("seats").unwrap(), &AttributeInput::Int(4));
    let refused = set.assign([("seats", 5), ("color", 1)]);
    assert!(matches!(refused, Err(Error::UnknownAttribute { name, .. }) if name == "color"));
    assert_eq!(set.fetch_value("seats").unwrap(), &AttributeInput::Int(5));

    let child = form.inherit();
    assert_eq!(
        format!("{:?}", child.type_for_attribute("places")),
        format!("{:?}", form.type_for_attribute("seats"))
    );
}

/// Rails `Type::Integer#changed?`: `"wibble"` casts to 0, and is still a change over a stored 0.
#[test]
fn text_that_is_no_number_is_a_change_over_zero() {
    let zero = Attribute::from_database("n", "0", Arc::new(Integer::new()));
    let changed = |text: &str| {
        let written = zero.with_value_from_user(text).unwrap();
        written.changed().unwrap()
    };
    assert!(!changed("0"));
    assert!(changed("wibble"));
    assert!(changed("1"));
}
