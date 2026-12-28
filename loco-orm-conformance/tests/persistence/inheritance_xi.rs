//! `inheritance_test.rb` class rows reopened by unit XI in the sprint (D2813): `compute_type` as a typed
//! lookup of a stored class name (`loco_orm::types::compute_type`), and abstract classes
//! (`AbstractModel`, `Base`, `Model::abstract_class`). `new` on an abstract class is a compile-fail
//! probe (`tests/ui/inheritance__test_new_with_*.rs`).
#![allow(non_snake_case)]

use loco_orm::model::{AbstractModel as _, Base, Model};
use loco_orm::types::compute_type;
use loco_orm_conformance::ar::assoc::xi::{
    LooseDescendant, LoosePerson, TightDescendant, TightPerson,
};
use loco_orm_conformance::oracle::check_err;
use loco_orm_conformance::prelude::*;
use serde_json::json;

/// The class names `Company.compute_type` resolves (the constants reachable from `Company`).
#[db_enum]
pub enum CompanyScope {
    #[stored("Author")]
    Author,
}

/// `{"__class": name}`: how the traces show a class.
fn class(name: &str) -> serde_json::Value {
    json!({ "__class": name })
}

#[tokio::test]
async fn inheritance__test_compute_type_success() {
    let _cx = Cx::new(&[]).await;
    let found = compute_type::<CompanyScope>("Company", "Author").map(|k| class(k.as_db()));
    check("L61", &found.unwrap_or_default());
}

#[tokio::test]
async fn inheritance__test_compute_type_nonexistent_constant() {
    // The error has no field for the name (`NameError#name`): it is read from the message, so L69 checks
    // no more than L68.
    let _cx = Cx::new(&[]).await;
    let result = compute_type::<CompanyScope>("Company", "NonexistentModel");
    check_err("L65", &result);
    let message = match &result {
        Err(loco_orm::Error::Configuration(message)) => message.clone(),
        _ => String::new(),
    };
    check("L68", &message);
    // `NameError#name`: the constant the message names.
    let name = message
        .strip_prefix("uninitialized constant ")
        .unwrap_or_default()
        .to_owned();
    check("L69", &name);
}

#[tokio::test]
async fn inheritance__test_abstract_class() {
    let _cx = Cx::new(&[]).await;
    check("L162", &!Base::abstract_class());
    check(
        "L163",
        &<LoosePerson as loco_orm::model::AbstractModel>::abstract_class(),
    );
    check("L164", &!<LooseDescendant as Model>::abstract_class());
}

#[tokio::test]
async fn inheritance__test_abstract_inheritance_base_class() {
    let _cx = Cx::new(&[]).await;
    check("L181", &class(LoosePerson::base_class_name()));
    check("L182", &LoosePerson::base_class());
    check("L183", &class(LooseDescendant::base_class_name()));
    check("L184", &LooseDescendant::base_class());
    check("L185", &class(TightPerson::base_class_name()));
    check("L186", &TightPerson::base_class());
    check("L187", &class(TightDescendant::base_class_name()));
    check("L188", &!TightDescendant::base_class());
}
