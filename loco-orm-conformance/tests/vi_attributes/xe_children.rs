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

#[tokio::test]
async fn attributes__test_serialize_boolean_for_both_string_types() {
    use loco_orm::types::StringAttr;
    let _cx = Cx::new(&[]).await;
    // `Type.lookup(:string)` and `Type.lookup(:immutable_string)`: one string type here; a boolean
    // is written as Rails' `"t"` / `"f"`.
    let written = |b: bool| Attr::<StringAttr<255>>::cast(b).unwrap().map(|a| a.0);
    check("L415", &written(true));
    check("L416", &written(false));
}

fn lol() -> String {
    "lol".to_owned()
}

/// `Class.new(ActiveRecord::Base) { self.table_name = "topics"; attribute :foo, :string, default: "lol" }`.
#[model(table = "topics")]
pub struct ViFooTopic {
    pub id: Id<ViFooTopic>,
    #[transient]
    #[column(initial = lol)]
    pub foo: Option<String>,
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_properly_interact_with_mutation_and_dirty(
) {
    use loco_orm::write::tracked::Tracked;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `child.create!; model = child.last`
    let created = ViFooTopic::new().create(&tx).await.unwrap();
    let mut model = Tracked::new(ViFooTopic::find(created.id, &tx).await.unwrap());
    // `model.foo << "asdf"` (the recorded L348 holds the Ruby String that this mutates afterwards)
    model.foo.as_mut().unwrap().push_str("asdf");
    check("L348", &model.foo);
    check("L351", &model.foo);
    check("L352", &model.attribute_changed(ViFooTopic::foo));
    // `model.reload`
    let mut model = Tracked::new(ViFooTopic::find(created.id, &tx).await.unwrap());
    check("L355", &model.foo);
    // `model.foo = "lol"`
    model.foo = Some("lol".to_owned());
    check("L358", &!model.changed());
}
