//! `attributes_test.rb` (`ActiveRecord::CustomPropertiesTest`).
//!
//! `attribute :overloaded_float, :integer` over a float column is `Attr<IntegerAttr<f64>>`: the
//! assignment is cast by the type (`Attr::cast("1.1")` is 1), the column holds a float. A
//! default is `#[column(initial = f)]`, called again by every `new()`. `type_for_attribute(..)`
//! answers the type's constants (`Attr::limit()`) or the column's own (`db.schema().column`).
use loco_orm::model::{Column, Model};
use loco_orm::reflect::Reflect;
use loco_orm::types::registry::{Options, TypeRegistry};
use loco_orm::types::{Attr, AttributeInput, AttributeType, DateTimeAttr};
use loco_orm::write::NewRow as _;
use loco_orm_conformance::ar::vi::*;
use loco_orm_conformance::prelude::*;

/// Type-object rows (`type_for_attribute(..)` identity: L100, L115, L336) are recorded opaque by
/// the oracle and Ruby type objects are not comparable, so they are deliberate compile-time pins.
///
/// `T: Same<U>` holds only when `T` and `U` are one type: Rails' `type_for_attribute(..)` identity
/// rows (`assert_equal`/`assert_kind_of` on type objects, recorded opaque) are held by the
/// compiler to the field's type.
trait Same<U> {}
impl<T> Same<T> for T {}

/// The two columns hold one Rust type.
const fn same_column_type<A: Column, B: Column>(_: A, _: B)
where
    A::Type: Same<B::Type>,
{
}

/// The column holds the Rust type `T`.
const fn column_is<T, C: Column>(_: C)
where
    C::Type: Same<T>,
{
}

/// `assert_kind_of Klass, value`: the compiler holds the value to the type.
fn kind_of<T>(_value: Option<T>) {}

/// `Klass.type_for_attribute("..").limit` of the column as the database has it, read from the
/// table and column of the field's own model.
async fn column_limit<C: Column>(cx: &Cx, _field: C) -> Option<usize> {
    cx.db()
        .schema()
        .column(<C::Model as Model>::TABLE, C::NAME)
        .await
        .unwrap_or_else(|e| panic!("reflect: {e}"))
        .unwrap_or_else(|| panic!("no column {}", C::NAME))
        .limit
        .and_then(|l| usize::try_from(l).ok())
}

/// `type_for_attribute(..).limit/precision/scale` of an `Attr` field: the type's own constants,
/// read through the field the model declares (not a freshly written `Attr` type).
trait AttrMeta {
    fn limit() -> Option<usize>;
    fn precision() -> Option<u32>;
    fn scale() -> Option<u32>;
}

impl<T: AttributeType> AttrMeta for Attr<T> {
    fn limit() -> Option<usize> {
        Self::limit()
    }
    fn precision() -> Option<u32> {
        Self::precision()
    }
    fn scale() -> Option<u32> {
        Self::scale()
    }
}

fn limit_of<C: Column>(_field: C) -> Option<usize>
where
    C::Type: AttrMeta,
{
    <C::Type as AttrMeta>::limit()
}

fn precision_of<C: Column>(_field: C) -> Option<u32>
where
    C::Type: AttrMeta,
{
    <C::Type as AttrMeta>::precision()
}

fn scale_of<C: Column>(_field: C) -> Option<u32>
where
    C::Type: AttrMeta,
{
    <C::Type as AttrMeta>::scale()
}

#[tokio::test]
async fn attributes__test_overloading_types() {
    let cx = Cx::new(&[]).await;
    // The new record holds the column's own default, 500.0, read through the integer type.
    let new = ViOverloaded::new().unsaved(cx.db()).await.expect("unsaved");
    check("L29", &new.get(ViOverloaded::overloaded_float).map(|a| a.0));
    check(
        "L30",
        &new.get(ViOverloaded::unoverloaded_float).map(|a| a.0),
    );
    let data = ViOverloaded::new()
        .set(
            ViOverloaded::overloaded_float,
            Attr::cast("1.1").expect("cast").expect("not nil"),
        )
        .set(
            ViOverloaded::unoverloaded_float,
            Attr::cast("1.1").expect("cast").expect("not nil"),
        );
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
        .set(
            ViOverloaded::overloaded_float,
            Attr::cast("2.2").expect("cast").expect("not nil"),
        )
        .create()
        .on(&tx)
        .await
        .expect("ok");
    let data = ViOverloaded::query()
        .order(ViOverloaded::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("ok");
    check("L58", &data.overloaded_float.as_ref().map(|a| a.0));
    // `assert_kind_of Integer`: the attribute's value type is an integer, by the field's type.
    kind_of::<i64>(data.overloaded_float.as_ref().map(|a| a.0));
    let plain = ViUnoverloaded::query()
        .order(ViUnoverloaded::id.desc())
        .first()
        .on(&tx)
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
    let data = ViOverloaded::new().set(
        ViOverloaded::overloaded_float,
        Attr::cast("3.3").expect("cast").expect("not nil"),
    );
    check(
        "L67",
        &data.attribute(ViOverloaded::overloaded_float).map(|a| a.0),
    );
}

#[tokio::test]
async fn attributes__test_overloaded_properties_with_limit() {
    let cx = Cx::new(&[]).await;
    check("L79", &limit_of(ViOverloaded::overloaded_string_with_limit));
    check(
        "L80",
        &column_limit(&cx, ViUnoverloaded::overloaded_string_with_limit).await,
    );
}

#[tokio::test]
async fn attributes__test_overloaded_default_but_keeping_its_own_type() {
    let cx = Cx::new(&[]).await;
    check(
        "L88",
        &column_limit(&cx, ViUnoverloaded::overloaded_string_with_limit).await,
    );
    check(
        "L89",
        &column_limit(&cx, ViWithDefault::overloaded_string_with_limit).await,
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
    check("L111", &precision_of(ViStartsAt::starts_at));
    check("L112", &limit_of(ViStartsAt::starts_at));
    check("L113", &scale_of(ViStartsAt::starts_at));
    // L115 `assert_kind_of ActiveRecord::Type::DateTime`: a Ruby type object, recorded opaque and
    // not comparable; deliberately a compile-time pin on the field's type.
    column_is::<Attr<DateTimeAttr<3, 2, 1>>, _>(ViStartsAt::starts_at);
    // L116 `assert_instance_of Time, klass.new.starts_at`: the default must have produced a
    // value (a `None` serializes as null, not as the recorded class); the value is a datetime by
    // the field's type.
    let starts_at = ViStartsAt::new()
        .attribute(ViStartsAt::starts_at)
        .map(|a| a.0);
    check("L116", &starts_at.map(TimeClass::of));
}

#[tokio::test]
async fn attributes__test_changing_defaults() {
    let cx = Cx::new(&[]).await;
    check(
        "L160",
        &ViOverloaded::new().attribute(ViOverloaded::string_with_default),
    );
    // The model declares no default: this one is the column's.
    let unoverloaded = ViUnoverloaded::new()
        .unsaved(cx.db())
        .await
        .expect("unsaved");
    check(
        "L161",
        &unoverloaded.get(ViUnoverloaded::string_with_default),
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
    // `model.counter_before_type_cast`: the default ran once, for this record. A default has the attribute's type
    // already, so its value before the cast is the value.
    let counter = || match model.before_type_cast(ViCounterC::overloaded_float) {
        AttributeInput::Float(n) => Some(n.trunc() as i64),
        other => panic!("{other:?}"),
    };
    check("L253", &counter());
    check("L254", &counter());
}

#[tokio::test]
async fn attributes__test_nonexistent_attribute() {
    let _cx = Cx::new(&[]).await;
    // `UnoverloadedType.new(non_existent_decimal: 1)` raises `UnknownAttributeError`: the setter does
    // not exist on that model, which `tests/ui/vi_unknown_attribute.rs` shows (L142).
    let data = ViOverloaded::new().set(
        ViOverloaded::non_existent_decimal,
        loco_orm::validate::DecimalInput::from(1),
    );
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
    ViOverloaded::new().create().on(&tx).await.expect("ok");
    let model = ViOverloaded::query()
        .order(ViOverloaded::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .expect("ok");
    check("L316", &model.non_existent_decimal);
    let changed = model.change().set(
        ViOverloaded::non_existent_decimal,
        loco_orm::validate::DecimalInput::from("123"),
    );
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
    ViChildDefault::new().create().on(&tx).await.expect("ok");
    let model = ViChildDefault::query()
        .order(ViChildDefault::id.desc())
        .first()
        .on(&tx)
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
async fn attributes__test_model_with_nonexistent_attribute_with_default_value_can_be_saved() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let saved = ViExtraTransient::new().create().on(&tx).await;
    check("L153", &saved.is_ok());
}

#[tokio::test]
async fn attributes__test_user_provided_defaults_are_persisted_even_if_unchanged() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let model = ViOverloaded::new().create().on(&tx).await.expect("created");
    let reloaded = model.reload().on(&tx).await.expect("reload");
    check("L260", &reloaded.string_with_default);
}

#[tokio::test]
async fn attributes__test_immutable_strings_by_default_retains_limit_information() {
    let cx = Cx::new(&[]).await;
    // `immutable_strings_by_default` makes an attribute's string one that cannot be changed through another name of
    // it. Rust's `String` has one owner, so there is no other kind to switch to (D6342): what is left of the test is
    // that a string column has its limit.
    check(
        "L400",
        &column_limit(&cx, ViOverloaded::inferred_string).await,
    );
}

/// `type_for_attribute(:overloaded_float) == type_for_attribute(:x)` of an `alias_attribute`: the alias is a
/// second name for the column, so it is one column of one type (the compiler holds the types, the names show it
/// is the one column).
#[tokio::test]
async fn attributes__test_type_for_attribute_supports_attribute_aliases() {
    use loco_orm_conformance::ar::assoc::xq::YamlTopic;
    let _cx = Cx::new(&[]).await;
    same_column_type(YamlTopic::heading, YamlTopic::title);
    loco_orm_conformance::oracle::check_held(
        "L75",
        &["assert_equal"],
        column_name(YamlTopic::heading) == column_name(YamlTopic::title),
    );
}

/// The column a field names.
const fn column_name<C: Column>(_: C) -> &'static str {
    C::NAME
}

#[tokio::test]
async fn attributes__test_unknown_type_error_is_raised() {
    let cx = Cx::new(&[]).await;
    // `attribute :foo, :unknown` looks the name up for the current adapter. A type is a Rust type here; one
    // named by a text comes from a registry, which also knows another name.
    let mut types = TypeRegistry::new();
    types.register("integer", Options::default(), |_| "integer");
    let dialect = cx.db().dialect();
    types.lookup_for(dialect, "integer", &[]).unwrap();
    check_err("L384", &types.lookup_for(dialect, "unknown", &[]));
}
