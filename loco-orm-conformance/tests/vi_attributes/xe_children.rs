//! `attributes_test.rb`, the child classes of `OverloadedType`. A model is one struct, so
//! "a child" is another model over the table that declares the same attribute, the grandchild one
//! with a `FloatAttr` field. What the rows observe is the value each type makes of `"4.4"`.
use loco_orm::model::Column;
use loco_orm::pg::{CustomRange, CustomRangeType, PgKind, PgRange};
use loco_orm::types::{
    Attr, AttributeInput, AttributeType, FloatAttr, IntegerAttr, LogicalType, SqlType,
};
use loco_orm_conformance::ar::vi::*;
use loco_orm_conformance::oracle::{check_completes, check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

/// `ChildOfOverloadedType`: the integer attribute of its parent, declared again.
#[model(table_name = "overloaded_types")]
pub struct ViChild {
    pub id: Id<ViChild>,
    pub overloaded_float: Option<Attr<IntegerAttr<f64>>>,
}

/// `GrandchildOfOverloadedType`: `attribute :overloaded_float, :float`.
#[model(table_name = "overloaded_types")]
pub struct ViGrandchild {
    pub id: Id<ViGrandchild>,
    pub overloaded_float: Option<Attr<FloatAttr>>,
}

#[tokio::test]
async fn attributes__test_children_inherit_custom_properties() {
    let _cx = Cx::new(&[]).await;
    let data = ViChild::new().set(
        ViChild::overloaded_float,
        Attr::cast("4.4").unwrap().unwrap(),
    );
    check(
        "L171",
        &data.attribute(ViChild::overloaded_float).map(|a| a.0),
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
    // The recorded L348 is the Ruby String after the `<<` below, so the comparison is made here.
    check_held(
        "L348",
        &["assert_equal"],
        model.foo.as_deref() == Some("lol"),
    );
    // `model.foo << "asdf"`
    model.foo.as_mut().unwrap().push_str("asdf");
    check("L351", &model.foo);
    check("L352", &model.attribute_changed(ViFooTopic::foo));
    // `model.reload`: the changed attribute has its default again.
    let mut model = Tracked::new(model.reload().on(&tx).await.unwrap());
    check("L355", &model.foo);
    // `model.foo = "lol"`
    model.foo = Some("lol".to_owned());
    check("L358", &!model.changed());
}

fn now_zoned() -> loco_orm::types::Attr<loco_orm::zone::ZonedAttr> {
    Attr::cast(chrono::Utc::now().naive_utc()).unwrap().unwrap()
}

/// What the attribute's type makes of a UTC time.
fn cast_utc<C, T>(_: C, utc: chrono::NaiveDateTime) -> Option<T::Value>
where
    T: AttributeType,
    C: Column<Type = Attr<T>>,
{
    T::cast(AttributeInput::Time(utc)).unwrap()
}

/// The kind of column the attribute's type is stored in.
fn stored_as<C: Column>(_: C) -> LogicalType {
    <C::Type as SqlType>::LOGICAL
}

/// `attribute :starts_at, :datetime, precision: 3, default: -> { Time.now.utc }` (the zoned type takes no
/// precision) and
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
    // `Time.zone = "Pacific Time (US & Canada)"`, `time_zone_aware_attributes = true`.
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        // `TimeZoneConverter`: the attribute's type turns a UTC time into the same instant in the zone.
        let utc = chrono::NaiveDate::from_ymd_opt(2024, 7, 1)
            .and_then(|d| d.and_hms_opt(1, 0, 0))
            .unwrap();
        let converts = |t: Option<TimeWithZone>| {
            t.is_some_and(|t| {
                t.time_zone() == pacific
                    && t.utc().naive_utc() == utc
                    && t.time() == utc - chrono::Duration::hours(7)
            })
        };
        let converter = &["assert_instance_of"];
        check_held(
            "L129",
            converter,
            converts(cast_utc(ViZonedTimes::starts_at, utc)),
        );
        check_held(
            "L130",
            converter,
            converts(cast_utc(ViZonedTimes::ends_at, utc)),
        );
        // The type it wraps is a datetime.
        let datetime = |l: LogicalType| l == LogicalType::Timestamp;
        check_held(
            "L131",
            &["assert_kind_of"],
            datetime(stored_as(ViZonedTimes::starts_at)),
        );
        check_held(
            "L132",
            &["assert_kind_of"],
            datetime(stored_as(ViZonedTimes::ends_at)),
        );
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
    check_held(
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
    check_held(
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

/// `attribute :my_array, :string, limit: 50, array: true`, `:my_int_array, :integer, array: true` and the two
/// `range: true` ones. An array element has no limit here.
#[model(table_name = "overloaded_types")]
pub struct ViCollections {
    pub id: Id<ViCollections>,
    #[transient]
    pub my_array: Option<Vec<String>>,
    #[transient]
    pub my_int_array: Option<Vec<i32>>,
    #[transient]
    pub my_range: Option<PgRange<CustomRange<TextRange>>>,
    #[transient]
    pub my_int_range: Option<PgRange<i32>>,
}

/// A range of strings: a range type of the database, by name.
pub struct TextRange;
impl CustomRangeType for TextRange {
    const NAME: &'static str = "stringrange";
    const MULTI_NAME: &'static str = "stringmultirange";
    type Subtype = String;
}

#[tokio::test]
async fn attributes__test_array_types_can_be_specified() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (strings, ints) = (
        stored_as(ViCollections::my_array),
        stored_as(ViCollections::my_int_array),
    );
    check_held("L274", &["refute_equal"], strings != ints);
    check_held("L275", &["assert_equal"], strings.name() == "text[]");
    check_held("L276", &["assert_equal"], ints.name() == "integer[]");
}

#[tokio::test]
async fn attributes__test_range_types_can_be_specified() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (strings, ints) = (
        stored_as(ViCollections::my_range),
        stored_as(ViCollections::my_int_range),
    );
    check_held("L289", &["refute_equal"], strings != ints);
    check_held(
        "L290",
        &["assert_equal"],
        strings == LogicalType::Pg(PgKind::CustomRange("stringrange")),
    );
    check_held(
        "L291",
        &["assert_equal"],
        ints == LogicalType::Pg(PgKind::Int4Range),
    );
}

/// `attribute :no_type`: an attribute that takes any value is a JSON value.
#[model(table_name = "overloaded_types")]
pub struct ViNoType {
    pub id: Id<ViNoType>,
    #[transient]
    pub no_type: Option<serde_json::Value>,
}

#[tokio::test]
async fn attributes__test_attributes_do_not_require_a_type() {
    let _cx = Cx::new(&[]).await;
    let held = |v: serde_json::Value| {
        ViNoType::new()
            .set(ViNoType::no_type, v)
            .attribute(ViNoType::no_type)
    };
    check("L371", &held(1.into()));
    check("L372", &held("foo".into()));
}

/// `Class.new(OverloadedType) { attribute :foo, :string }`.
#[model(table_name = "overloaded_types")]
pub struct ViLateFoo {
    pub id: Id<ViLateFoo>,
    #[transient]
    pub foo: Option<String>,
}

#[tokio::test]
async fn attributes__test_attributes_do_not_require_a_connection_is_established() {
    let _cx = Cx::new(&[]).await;
    // `assert_not_called(ActiveRecord::Base, :lease_connection)`: the attributes of the model, its types and a
    // new record with a value are had without a statement (and without a database argument).
    let (foo, sql) = capture(async {
        let names = ViLateFoo::attribute_names();
        let value = ViLateFoo::new()
            .set(ViLateFoo::foo, "bar")
            .attribute(ViLateFoo::foo);
        names.contains(&"foo")
            && ViLateFoo::attribute_types().len() == names.len()
            && value.as_deref() == Some("bar")
    })
    .await;
    check("L376", &sql.statements.len());
    check_completes(foo);
}
