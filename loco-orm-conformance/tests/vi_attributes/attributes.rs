//! `attributes_test.rb` (`ActiveRecord::CustomPropertiesTest`).
//!
//! `attribute :overloaded_float, :integer` over a float column is `Attr<IntegerAttr<f64>>`: the
//! assignment is cast by the type (`Attr::cast("1.1")` is 1), the column holds a float. A
//! default is `#[column(initial = f)]`, called again by every `new()`. `type_for_attribute(..)`
//! answers the type's constants (`Attr::limit()`) or the column's own (`db.schema().column`).
use loco_orm::model::Column;
use loco_orm::reflect::Reflect;
use loco_orm::types::{Attr, DateTimeAttr, FloatAttr, IntegerAttr, StringAttr};
use loco_orm_conformance::ar::vi::*;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

/// `T: Same<U>` holds only when `T` and `U` are one type: Rails' `type_for_attribute(..)` identity
/// rows (`assert_equal`/`assert_kind_of` on type objects, recorded opaque) are held by the
/// compiler to the field's type.
trait Same<U> {}
impl<T> Same<T> for T {}

/// The two columns hold one Rust type.
fn same_column_type<A: Column, B: Column>(_: A, _: B)
where
    A::Type: Same<B::Type>,
{
}

/// The column holds the Rust type `T`.
fn column_is<T, C: Column>(_: C)
where
    C::Type: Same<T>,
{
}

/// `assert_kind_of Klass, value`: the compiler holds the value to the type.
fn kind_of<T>(_value: Option<T>) {}

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// `Foo.type_for_attribute("..").limit` of the column as the database has it.
async fn column_limit(cx: &Cx, name: &str) -> Option<usize> {
    cx.db()
        .schema()
        .column("overloaded_types", name)
        .await
        .unwrap_or_else(|e| panic!("reflect: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
        .limit
        .and_then(|l| usize::try_from(l).ok())
}

#[tokio::test]
async fn attributes__test_overloading_types() {
    let _cx = Cx::new(&[]).await;
    let data = ViOverloaded::new();
    check(
        "L29",
        &data.attribute(ViOverloaded::overloaded_float).map(|a| a.0),
    );
    check(
        "L30",
        &data
            .attribute(ViOverloaded::unoverloaded_float)
            .map(|a| a.0),
    );
    let data = data
        .overloaded_float(Attr::cast("1.1").expect("cast").expect("not nil"))
        .unoverloaded_float(Attr::cast("1.1").expect("cast").expect("not nil"));
    check(
        "L35",
        &data.attribute(ViOverloaded::overloaded_float).map(|a| a.0),
    );
    check(
        "L36",
        &data
            .attribute(ViOverloaded::unoverloaded_float)
            .map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_overloaded_properties_save() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    ViOverloaded::new()
        .overloaded_float(Attr::cast("2.2").expect("cast").expect("not nil"))
        .create(&tx)
        .await
        .expect("ok");
    let data = ViOverloaded::query()
        .order_by(ViOverloaded::id.desc())
        .first(&tx)
        .await
        .unwrap()
        .expect("ok");
    check("L58", &data.overloaded_float.as_ref().map(|a| a.0));
    // `assert_kind_of Integer`: the attribute's value type is an integer, by the field's type.
    kind_of::<i64>(data.overloaded_float.as_ref().map(|a| a.0));
    let plain = ViUnoverloaded::query()
        .order_by(ViUnoverloaded::id.desc())
        .first(&tx)
        .await
        .unwrap()
        .expect("ok");
    check("L60", &plain.overloaded_float.as_ref().map(|a| a.0));
    // `assert_kind_of Float`.
    kind_of::<f64>(plain.overloaded_float.as_ref().map(|a| a.0));
}

#[tokio::test]
async fn attributes__test_properties_assigned_in_constructor() {
    let _cx = Cx::new(&[]).await;
    let data =
        ViOverloaded::new().overloaded_float(Attr::cast("3.3").expect("cast").expect("not nil"));
    check(
        "L67",
        &data.attribute(ViOverloaded::overloaded_float).map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_overloaded_properties_with_limit() {
    let cx = Cx::new(&[]).await;
    check("L79", &Attr::<StringAttr<50>>::limit());
    check(
        "L80",
        &column_limit(&cx, "overloaded_string_with_limit").await,
    );
}

#[tokio::test]
async fn attributes__test_overloaded_default_but_keeping_its_own_type() {
    let cx = Cx::new(&[]).await;
    check(
        "L88",
        &column_limit(&cx, "overloaded_string_with_limit").await,
    );
    check(
        "L89",
        &column_limit(&cx, "overloaded_string_with_limit").await,
    );
    check(
        "L91",
        &ViUnoverloaded::new().attribute(ViUnoverloaded::overloaded_string_with_limit),
    );
    check(
        "L92",
        &ViWithDefault::new().attribute(ViWithDefault::overloaded_string_with_limit),
    );
}

#[tokio::test]
async fn attributes__test_attributes_with_overridden_types_keep_their_type_when_a_default_value_is_configured_separately(
) {
    let _cx = Cx::new(&[]).await;
    // The subclass keeps the parent's type: both fields are the same attribute type.
    same_column_type(
        ViChildDefault::overloaded_float,
        ViOverloaded::overloaded_float,
    );
    check(
        "L101",
        &ViChildDefault::new()
            .attribute(ViChildDefault::overloaded_float)
            .map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_extra_options_are_forwarded_to_the_type_caster_constructor() {
    let _cx = Cx::new(&[]).await;
    check("L111", &Attr::<DateTimeAttr<3, 2, 1>>::precision());
    check("L112", &Attr::<DateTimeAttr<3, 2, 1>>::limit());
    check("L113", &Attr::<DateTimeAttr<3, 2, 1>>::scale());
    // The type object is the one the field declares (the adapter's own class name is Ruby's).
    column_is::<Attr<DateTimeAttr<3, 2, 1>>, _>(ViStartsAt::starts_at);
    let starts_at = ViStartsAt::new().attribute(ViStartsAt::starts_at);
    // `assert_instance_of Time`: the value is a datetime.
    kind_of::<NaiveDateTime>(starts_at.map(|a| a.0));
}

#[tokio::test]
async fn attributes__test_changing_defaults() {
    let _cx = Cx::new(&[]).await;
    check(
        "L160",
        &ViOverloaded::new().attribute(ViOverloaded::string_with_default),
    );
    check(
        "L161",
        &ViUnoverloaded::new().attribute(ViUnoverloaded::string_with_default),
    );
}

#[tokio::test]
async fn attributes__test_defaults_are_not_touched_on_the_columns() {
    let cx = Cx::new(&[]).await;
    let column = cx
        .db()
        .schema()
        .column("overloaded_types", "string_with_default")
        .await
        .unwrap_or_else(|e| panic!("reflect: {e}"))
        .unwrap_or_else(|| panic!("no column"));
    check("L165", &column.default_text());
}

#[tokio::test]
async fn attributes__test_the_given_default_value_is_cast_from_user() {
    let _cx = Cx::new(&[]).await;
    check(
        "L219",
        &ViWibble::new()
            .attribute(ViWibble::inferred_string)
            .map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_procs_for_default_values() {
    let _cx = Cx::new(&[]).await;
    check(
        "L228",
        &ViCounterA::new()
            .attribute(ViCounterA::overloaded_float)
            .map(|a| a.0),
    );
    check(
        "L229",
        &ViCounterA::new()
            .attribute(ViCounterA::overloaded_float)
            .map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_procs_for_default_values_are_evaluated_even_after_column_defaults_is_called(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L238",
        &ViCounterB::new()
            .attribute(ViCounterB::overloaded_float)
            .map(|a| a.0),
    );
    // `klass.column_defaults` calls the proc once
    std::hint::black_box(ViCounterB::column_defaults());
    check(
        "L243",
        &ViCounterB::new()
            .attribute(ViCounterB::overloaded_float)
            .map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_procs_are_memoized_before_type_casting() {
    let _cx = Cx::new(&[]).await;
    let model = ViCounterC::new();
    check(
        "L253",
        &model.attribute(ViCounterC::overloaded_float).map(|a| a.0),
    );
    check(
        "L254",
        &model.attribute(ViCounterC::overloaded_float).map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_nonexistent_attribute() {
    let _cx = Cx::new(&[]).await;
    // `UnoverloadedType.new(non_existent_decimal: 1)` raises `UnknownAttributeError`: the setter does
    // not exist on that model, which `tests/ui/vi_unknown_attribute.rs` shows (L142).
    let data = ViOverloaded::new().non_existent_decimal(1);
    check("L141", &data.attribute(ViOverloaded::non_existent_decimal));
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_are_not_dirty_when_unchanged() {
    let _cx = Cx::new(&[]).await;
    let unchanged = !ViOverloaded::new().will_save_change_to(ViOverloaded::non_existent_decimal);
    check("L309", &unchanged);
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_are_always_initialized() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    ViOverloaded::new().create(&tx).await.expect("ok");
    let model = ViOverloaded::query()
        .order_by(ViOverloaded::id.desc())
        .first(&tx)
        .await
        .unwrap()
        .expect("ok");
    check("L316", &model.non_existent_decimal);
    let changed = model.change().non_existent_decimal("123");
    check(
        "L318",
        &changed.attribute(ViOverloaded::non_existent_decimal),
    );
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_return_the_default_on_models_loaded_from_database(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    ViChildDefault::new().create(&tx).await.expect("ok");
    let model = ViChildDefault::query()
        .order_by(ViChildDefault::id.desc())
        .first(&tx)
        .await
        .unwrap()
        .expect("ok");
    check("L328", &model.non_existent_decimal);
}

#[tokio::test]
async fn attributes__test_attributes_not_backed_by_database_columns_keep_their_type_when_a_default_value_is_configured_separately(
) {
    let _cx = Cx::new(&[]).await;
    // The transient keeps its decimal type under a separate default.
    kind_of::<Decimal>(ViChildDefault::new().attribute(ViChildDefault::non_existent_decimal));
    check(
        "L337",
        &ViChildDefault::new().attribute(ViChildDefault::non_existent_decimal),
    );
}

#[tokio::test]
async fn attributes__test_overloading_properties_does_not_attribute_method_order() {
    // `attribute_names` is the columns, then the attributes no column backs.
    let _cx = Cx::new(&[]).await;
    check("L183", &ViOverloaded::attribute_names());
}

#[tokio::test]
async fn attributes__test_array_types_can_be_specified() {
    // `OID::Array.new(Type::String.new(limit: 50))`: Ruby type objects compared for equality
    if gap("attribute-type-objects") {
        return;
    }
    unreachable!("known gap: attribute-type-objects");
}

#[tokio::test]
async fn attributes__test_range_types_can_be_specified() {
    // `OID::Range.new(Type::Integer.new)`: Ruby type objects compared for equality
    if gap("attribute-type-objects") {
        return;
    }
    unreachable!("known gap: attribute-type-objects");
}
