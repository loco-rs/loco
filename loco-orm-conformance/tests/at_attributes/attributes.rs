//! `attributes_test.rb`. `OverloadedType` is `ar::attribute :string_with_default, default: ..`:
//! a `#[column(generate = f)]` fill (the column keeps its own database default), and a
//! `#[transient]` field is an `attribute` with no column. The rows that need the attribute API
//! itself are in `gaps.rs`.
use loco_orm_conformance::prelude::*;

fn overloaded_default() -> String {
    "the overloaded default".to_owned()
}

/// `OverloadedType` (`attributes_test.rb:5`) over `overloaded_types`.
#[model(table = "overloaded_types")]
pub struct OverloadedType {
    pub id: Id<OverloadedType>,
    pub overloaded_float: Option<f64>,
    pub unoverloaded_float: Option<f64>,
    pub overloaded_string_with_limit: Option<String>,
    #[column(generate = overloaded_default)]
    pub string_with_default: Option<String>,
    pub inferred_string: Option<String>,
    pub overloaded_boolean: Option<bool>,
    pub starts_at: Option<NaiveDateTime>,
    pub ends_at: Option<NaiveDateTime>,
}

impl OverloadedType {
    /// `alias_attribute :x, :overloaded_float`.
    pub const x: overloaded_type::overloaded_float = overloaded_type::overloaded_float;
}

/// `Class.new(OverloadedType) { attribute :non_existent_string_with_default, :string, default: .. }`.
#[model(table = "overloaded_types")]
pub struct OverloadedWithVirtual {
    pub id: Id<OverloadedWithVirtual>,
    pub overloaded_float: Option<f64>,
    #[transient]
    pub non_existent_string_with_default: String,
}

#[tokio::test]
async fn attributes__test_type_for_attribute_supports_attribute_aliases() {
    // Rails ran this test, but every value its assertions recorded is an opaque Ruby object:
    // the oracle holds no value to compare, so every check was a skip (D242, D254).
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "oracle-opaque-value",
    ) || loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "oracle-opaque-value",
    ) {
        return;
    }
    unreachable!("known gap: oracle-opaque-value");
}

#[tokio::test]
async fn attributes__test_model_with_nonexistent_attribute_with_default_value_can_be_saved() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let saved = OverloadedWithVirtual::new()
        .non_existent_string_with_default("nonexistent")
        .create(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // `assert model.save` records `true`: the row is stored and the virtual attribute kept its
    // default.
    let stored = OverloadedWithVirtual::filter(OverloadedWithVirtual::id.eq(saved.id))
        .count(&tx)
        .await
        .unwrap();
    check(
        "L153",
        &(stored == 1 && saved.non_existent_string_with_default == "nonexistent"),
    );
}

#[tokio::test]
async fn attributes__test_user_provided_defaults_are_persisted_even_if_unchanged() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let model = OverloadedType::new().create(&tx).await.expect("create!");
    let model = model.reload(&tx).await.expect("reload");
    check("L260", &model.string_with_default);
}
