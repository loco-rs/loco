//! `attributes_test.rb`, the child classes of `OverloadedType`. A model is one struct, so
//! "a child" is the model that declares the same attribute: the integer type is
//! `ViOverloaded`'s own, the grandchild's float override is a model over the table with a
//! `FloatAttr` field. What the rows observe is the value each type makes of `"4.4"`.
use loco_orm::types::{Attr, FloatAttr};
use loco_orm_conformance::ar::vi::*;
use loco_orm_conformance::prelude::*;

/// `GrandchildOfOverloadedType`: `attribute :overloaded_float, :float`.
#[model(table_name = "overloaded_types")]
pub struct ViGrandchild {
    pub id: Id<ViGrandchild>,
    pub overloaded_float: Option<Attr<FloatAttr>>,
}

#[tokio::test]
async fn attributes__test_children_inherit_custom_properties() {
    let _cx = Cx::new(&[]).await;
    let data = ViOverloaded::new().set(
        ViOverloaded::overloaded_float,
        Attr::cast("4.4").unwrap().unwrap(),
    );
    check(
        "L171",
        &data.attribute(ViOverloaded::overloaded_float).map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_children_can_override_parents() {
    let _cx = Cx::new(&[]).await;
    let data = ViGrandchild::new().set(
        ViGrandchild::overloaded_float,
        Attr::cast("4.4").unwrap().unwrap(),
    );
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
#[model(table_name = "topics")]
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
    let created = ViFooTopic::new().create().on(&tx).await.unwrap();
    let mut model = Tracked::new(ViFooTopic::find(created.id).on(&tx).await.unwrap());
    // `model.foo << "asdf"` (the recorded L348 holds the Ruby String that this mutates afterwards)
    model.foo.as_mut().unwrap().push_str("asdf");
    check("L348", &model.foo);
    check("L351", &model.foo);
    check("L352", &model.attribute_changed(ViFooTopic::foo));
    // `model.reload`
    let mut model = Tracked::new(ViFooTopic::find(created.id).on(&tx).await.unwrap());
    check("L355", &model.foo);
    // `model.foo = "lol"`
    model.foo = Some("lol".to_owned());
    check("L358", &!model.changed());
}

fn now_zoned() -> loco_orm::types::Attr<loco_orm::zone::ZonedAttr> {
    loco_orm::types::Attr(loco_orm::zone::current().show(chrono::Utc::now()))
}

/// `attribute :starts_at, :datetime, precision: 3, default: -> { Time.now.utc }` and
/// `attribute :ends_at, default: ..` under `time_zone_aware_attributes`: both read as a
/// `TimeWithZone` in the current zone.
#[model(table_name = "overloaded_types")]
pub struct ViZonedTimes {
    pub id: Id<ViZonedTimes>,
    #[column(initial = now_zoned)]
    pub starts_at: Option<loco_orm::types::Attr<loco_orm::zone::ZonedAttr>>,
    #[column(initial = now_zoned)]
    pub ends_at: Option<loco_orm::types::Attr<loco_orm::zone::ZonedAttr>>,
}

#[tokio::test]
async fn attributes__test_time_zone_aware_attribute() {
    use loco_orm::zone::{with_zone, TimeWithZone, TimeZone};
    let _cx = Cx::new(&[]).await;
    // `Time.zone = "Pacific Time (US & Canada)"`, `time_zone_aware_attributes = true`. The type
    // objects (L129-L132) are held by the field types; L133 and L134 are the values.
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        let record = ViZonedTimes::new();
        let class = |t: Option<TimeWithZone>| {
            t.filter(|t| t.time_zone() == pacific)
                .map(|_| Class("ActiveSupport::TimeWithZone"))
        };
        check(
            "L133",
            &class(record.attribute(ViZonedTimes::starts_at).map(|a| a.0)),
        );
        check(
            "L134",
            &class(record.attribute(ViZonedTimes::ends_at).map(|a| a.0)),
        );
    })
    .await;
}

/// A Ruby class in the trace: `{"__class": name}`.
struct Class(&'static str);

impl loco_orm_conformance::ser::Ser for Class {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__class": self.0 })
    }
}

/// `klass.attribute :wibble, Type::Value.new` on a child of `OverloadedType`: the same attributes and one more.
#[model(table_name = "overloaded_types")]
pub struct ViOverloadedWibble {
    pub id: Id<ViOverloadedWibble>,
    #[column(initial = five_hundred)]
    pub overloaded_float: Option<Attr<loco_orm::types::IntegerAttr<f64>>>,
    pub unoverloaded_float: Option<Attr<FloatAttr>>,
    pub overloaded_string_with_limit: Option<Attr<loco_orm::types::StringAttr<50>>>,
    #[column(initial = overloaded_default)]
    pub string_with_default: Option<String>,
    pub inferred_string: Option<String>,
    pub overloaded_boolean: Option<bool>,
    pub starts_at: Option<chrono::NaiveDateTime>,
    pub ends_at: Option<chrono::NaiveDateTime>,
    #[transient(decimal)]
    pub non_existent_decimal: Option<loco_orm::Decimal>,
    #[transient]
    pub wibble: Option<String>,
}

#[tokio::test]
async fn attributes__test_caches_are_cleared() {
    let _cx = Cx::new(&[]).await;
    // `klass = Class.new(OverloadedType)`: the attribute caches (types, defaults, names) all count the same attributes.
    check(
        "L190",
        &i64::try_from(ViOverloaded::attribute_types().len()).unwrap(),
    );
    check(
        "L191",
        &i64::try_from(ViOverloaded::attribute_defaults().len()).unwrap(),
    );
    check(
        "L192",
        &i64::try_from(ViOverloaded::attribute_names().len()).unwrap(),
    );
    loco_orm_conformance::oracle::check_held(
        "L193",
        &["refute"],
        !ViOverloaded::attribute_names().contains(&"wibble"),
    );
    // `klass.attribute :wibble, Type::Value.new`: one more of each.
    check(
        "L197",
        &i64::try_from(ViOverloadedWibble::attribute_types().len()).unwrap(),
    );
    check(
        "L198",
        &i64::try_from(ViOverloadedWibble::attribute_defaults().len()).unwrap(),
    );
    check(
        "L199",
        &i64::try_from(ViOverloadedWibble::attribute_names().len()).unwrap(),
    );
    loco_orm_conformance::oracle::check_held(
        "L200",
        &["assert_includes"],
        ViOverloadedWibble::attribute_names().contains(&"wibble"),
    );
}

/// `parent.attribute(:foo, Type::Value.new)` declared after the child loaded: the child has it too (a model is one
/// struct, so the attribute is on the model that declares it).
#[model(table_name = "topics")]
pub struct ViTopicChild {
    pub id: Id<ViTopicChild>,
    #[transient]
    pub foo: Option<String>,
}

#[tokio::test]
async fn attributes__test_attributes_added_after_subclasses_load_are_inherited() {
    let _cx = Cx::new(&[]).await;
    let child = ViTopicChild::new().set(ViTopicChild::foo, "bar");
    check(
        "L305",
        &child
            .attribute(ViTopicChild::foo)
            .map(|v| loco_orm_conformance::mig::Sym::new(&v)),
    );
}
