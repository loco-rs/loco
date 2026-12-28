//! `activemodel/test/cases/model_test.rb`: 8 manifest rows.
//!
//! The Ruby module `DefaultValue` wraps `initialize`, before or after `ActiveModel::Model` in the ancestors; the port's
//! trait wraps `new`.

use crate::support::object;
use loco_orm::attributes::{AttributeRegistration, Typed};
use loco_orm::types::{AttributeInput, StringAttr};
use loco_orm::write::Built;
use loco_orm::{Build, OrNew};
use loco_orm_conformance::oracle::check_raised;
use loco_orm_conformance::prelude::*;

#[model(primary_key = none)]
struct BasicModel {
    attr: Option<String>,
    hello: Option<String>,
}

#[model(primary_key = none, model_name = "ModelTest::SimpleModel")]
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

/// `BasicModelWithReversedMixins`: the default is there first, and the parameters replace it.
#[model(primary_key = none)]
struct Reversed {
    attr: Option<String>,
}

impl DefaultValue for Reversed {
    fn with_default(params: Build<Self>) -> Built<Self> {
        let default = Self::new().set(Self::attr, "default value");
        Self::query().create_with(default).build(params)
    }
}

#[tokio::test]
async fn am__model__test_initialize_with_params() {
    let _cx = Cx::active_model().await;
    let object = BasicModel::with_default(BasicModel::new().set(BasicModel::attr, "value"));
    check("L42", &object.get(BasicModel::attr));
}

#[tokio::test]
async fn am__model__test_initialize_with_params_and_mixins_reversed() {
    let _cx = Cx::active_model().await;
    let params = Reversed::new().set(Reversed::attr, "value");
    let object = Reversed::with_default(params);
    check("L47", &object.get(Reversed::attr));
}

#[tokio::test]
async fn am__model__test_initialize_with_nil_or_empty_hash_params_does_not_explode() {
    let _cx = Cx::active_model().await;
    // `new()`, `new(nil)` and `new({})` are one call.
    let _ = BasicModel::with_default(BasicModel::new());
    let simple = SimpleModel::query().build(SimpleModel::new().set(SimpleModel::attr, "value"));
    check("L51", &object(&simple));
}

#[tokio::test]
async fn am__model__test_persisted_is_always_false() {
    // What `new` builds is of a type that no stored row has, so it has no `persisted?` of its own:
    // `OrNew`, which may hold either, is asked.
    let _cx = Cx::active_model().await;
    let object = BasicModel::with_default(BasicModel::new().set(BasicModel::attr, "value"));
    check("L61", &OrNew::New(object).persisted());
}

#[tokio::test]
async fn am__model__test_mixin_inclusion_chain() {
    let _cx = Cx::active_model().await;
    let object = BasicModel::with_default(BasicModel::new());
    check("L66", &object.get(BasicModel::attr));
}

#[tokio::test]
async fn am__model__test_mixin_initializer_when_args_exist() {
    let _cx = Cx::active_model().await;
    let object = BasicModel::with_default(BasicModel::new().set(BasicModel::hello, "world"));
    check("L71", &object.get(BasicModel::hello));
}

/// `SimpleModel.new(hello: "world")`: a value given under a name the model does not declare. Rails
/// asserts the class of the error only.
#[tokio::test]
async fn am__model__test_mixin_initializer_when_args_dont_exist() {
    let _cx = Cx::active_model().await;
    let class = AttributeRegistration::new();
    class.attribute("attr", Typed::<StringAttr<250>>::new());
    let assigned = class.default_attributes().assign([("hello", "world")]);
    check_raised(
        "L75",
        "ActiveModel::UnknownAttributeError",
        assigned.as_ref().err().map(|e| e.label()),
    );
}
