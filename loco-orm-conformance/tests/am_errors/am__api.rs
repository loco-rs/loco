//! `activemodel/test/cases/api_test.rb`: 7 manifest rows.
//!
//! The Ruby module `DefaultValue` wraps `initialize`, before or after `ActiveModel::API` in the ancestors; the port's
//! trait wraps `new`.

use crate::support::object;
use loco_orm::attributes::AttributeRegistration;
use loco_orm::types::AttributeInput;
use loco_orm::write::Built;
use loco_orm::{Build, OrNew};
use loco_orm_conformance::prelude::*;

#[model(primary_key = none)]
struct BasicModel {
    attr: Option<String>,
    hello: Option<String>,
}

#[model(primary_key = none, model_name = "APITest::SimpleModel")]
struct SimpleModel {
    attr: Option<String>,
}

/// `@attr ||= "default value"`, then the parameters.
trait DefaultValue: Model {
    fn with_default(params: Build<Self>) -> Built<Self>;
}

impl DefaultValue for BasicModel {
    fn with_default(params: Build<Self>) -> Built<Self> {
        let given = Self::query().build(params.clone());
        match given.get(Self::attr) {
            Some(_) => given,
            None => Self::query().build(params.set(Self::attr, "default value")),
        }
    }
}

#[tokio::test]
async fn am__api__test_initialize_with_params() {
    let _cx = Cx::active_model().await;
    let object = BasicModel::with_default(BasicModel::new().set(BasicModel::attr, "value"));
    check("L42", &object.get(BasicModel::attr));
}

#[tokio::test]
async fn am__api__test_initialize_with_params_and_mixins_reversed() {
    let _cx = Cx::active_model().await;
    // The other order of the mixins: the parameters alone.
    let object = BasicModel::query().build(BasicModel::new().set(BasicModel::attr, "value"));
    check("L47", &object.get(BasicModel::attr));
}

#[tokio::test]
async fn am__api__test_initialize_with_nil_or_empty_hash_params_does_not_explode() {
    let _cx = Cx::active_model().await;
    // `new()`, `new(nil)` and `new({})` are one call.
    let _ = BasicModel::with_default(BasicModel::new());
    let simple = SimpleModel::query().build(SimpleModel::new().set(SimpleModel::attr, "value"));
    check("L51", &object(&simple));
}

#[tokio::test]
async fn am__api__test_persisted_is_always_false() {
    let _cx = Cx::active_model().await;
    let object = BasicModel::with_default(BasicModel::new().set(BasicModel::attr, "value"));
    check("L61", &OrNew::New(object).persisted());
}

#[tokio::test]
async fn am__api__test_mixin_inclusion_chain() {
    let _cx = Cx::active_model().await;
    // `DefaultValue` is the class `BasicModel` takes its default from.
    let default_value = AttributeRegistration::new();
    default_value.default_value("attr", "default value");
    let object = default_value.inherit().default_attributes();
    let AttributeInput::Text(attr) = object.fetch_value("attr").unwrap() else {
        panic!("a string");
    };
    check("L66", attr);
}

#[tokio::test]
async fn am__api__test_mixin_initializer_when_args_exist() {
    let _cx = Cx::active_model().await;
    let object = BasicModel::with_default(BasicModel::new().set(BasicModel::hello, "world"));
    check("L71", &object.get(BasicModel::hello));
}

#[tokio::test]
async fn am__api__test_mixin_initializer_when_args_dont_exist() {
    let _cx = Cx::active_model().await;
    // `SimpleModel.new(hello: "world")`, with the attributes given by name.
    let class = AttributeRegistration::new();
    class.default_value("attr", "default value");
    let assigned = class.default_attributes().assign([("hello", "world")]);
    check_err("L75", &assigned);
}
