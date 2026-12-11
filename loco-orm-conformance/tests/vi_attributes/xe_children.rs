//! `attributes_test.rb`, the child classes of `OverloadedType`. A model is one struct, so
//! "a child" is the model that declares the same attribute: the integer type is
//! `ViOverloaded`'s own, the grandchild's float override is a model over the table with a
//! `FloatAttr` field. What the rows observe is the value each type makes of `"4.4"`.
use loco_orm::types::{Attr, FloatAttr};
use loco_orm_conformance::ar::vi::*;
use loco_orm_conformance::prelude::*;

/// `GrandchildOfOverloadedType`: `attribute :overloaded_float, :float`.
#[model(table = "overloaded_types")]
pub struct ViGrandchild {
    pub id: Id<ViGrandchild>,
    pub overloaded_float: Option<Attr<FloatAttr>>,
}

#[tokio::test]
async fn attributes__test_children_inherit_custom_properties() {
    let _cx = Cx::new(&[]).await;
    let data = ViOverloaded::new().overloaded_float(Attr::cast("4.4").unwrap().unwrap());
    check(
        "L171",
        &data.attribute(ViOverloaded::overloaded_float).map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_children_can_override_parents() {
    let _cx = Cx::new(&[]).await;
    let data = ViGrandchild::new().overloaded_float(Attr::cast("4.4").unwrap().unwrap());
    check(
        "L177",
        &data.attribute(ViGrandchild::overloaded_float).map(|a| a.0),
    );
}
