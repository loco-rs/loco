//! `attributes_dirty_test.rb`: `Tracked` holds the model that is changed in place.
#![allow(
    clippy::unnecessary_wraps,
    reason = "the callback or column type gives the signature"
)]
use loco_orm::types::{Attr, AttributeInput, Bind, IntegerAttr};
use loco_orm::write::tracked::Tracked;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::bind;
use serde_json::Value;

/// `DirtyModel`: `attribute :name, :string`, `:color, :string`, `:size, :integer`, no table.
#[derive(Default)]
#[model(primary_key = none)]
struct DirtyModel {
    name: Option<String>,
    color: Option<String>,
    size: Option<Attr<IntegerAttr<i64>>>,
}

/// `@model = DirtyModel.new`.
fn new_model() -> Tracked<DirtyModel> {
    Tracked::new(DirtyModel::default())
}

/// The value of a `String` attribute.
fn text(value: &str) -> Option<String> {
    Some(value.to_owned())
}

/// A `changes` hash: the values before and after, by name.
fn pairs(changes: &[(&'static str, Bind, Bind)]) -> Value {
    changes
        .iter()
        .map(|(name, was, now)| ((*name).to_owned(), Value::from(vec![bind(was), bind(now)])))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// A `changed_attributes` hash: the original values by name.
fn originals(model: &Tracked<DirtyModel>) -> Value {
    model
        .changed_attributes()
        .iter()
        .map(|(name, was)| ((*name).to_owned(), bind(was)))
        .collect::<serde_json::Map<_, _>>()
        .into()
}

/// `size = "2.3"`: the integer cast of the assigned string.
fn size(value: &str) -> Option<Attr<IntegerAttr<i64>>> {
    Attr::cast(AttributeInput::from(value)).expect("a number")
}

#[tokio::test]
async fn am__attributes_dirty__test_setting_attribute_will_result_in_change() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    check("L24", &!model.changed());
    check("L25", &!model.attribute_changed(DirtyModel::name));
    model.name = text("Ringo");
    check("L27", &model.changed());
    check("L28", &model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__attributes_dirty__test_list_of_changed_attribute_keys() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    check("L32", &model.changed_names());
    model.name = text("Paul");
    check("L34", &model.changed_names());
}

#[tokio::test]
async fn am__attributes_dirty__test_changes_to_attribute_values() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    check("L38", &model.attribute_change(DirtyModel::name));
    model.name = text("John");
    check("L40", &model.attribute_change(DirtyModel::name));
}

#[tokio::test]
async fn am__attributes_dirty__test_checking_if_an_attribute_has_changed_to_a_particular_value() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Ringo");
    let from_nil = || model.attribute_changed_from(DirtyModel::name, None);
    let from = |name: &str| model.attribute_changed_from(DirtyModel::name, name);
    let to = |name: &str| model.attribute_changed_into(DirtyModel::name, name);
    check("L45", &(from_nil() && to("Ringo")));
    check("L46", &(from("Pete") && to("Ringo")));
    check("L47", &to("Ringo"));
    check("L48", &to("Pete"));
    check("L49", &from_nil());
    check("L50", &from("Pete"));
}

#[tokio::test]
async fn am__attributes_dirty__test_changes_accessible_through_both_strings_and_symbols() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("David");
    check("L55", &model.attribute_change(DirtyModel::name));
    check("L56", &pairs(&model.changes())["name"]);
}

#[tokio::test]
async fn am__attributes_dirty__test_be_consistent_with_symbols_arguments_after_the_changes_are_applied(
) {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("David");
    check("L61", &model.attribute_changed(DirtyModel::name));
    model.changes_applied();
    model.name = text("Rafael");
    check("L64", &model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__attributes_dirty__test_attribute_mutation() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Yam");
    model.changes_applied();
    check("L70", &!model.attribute_changed(DirtyModel::name));
    if let Some(name) = &mut model.name {
        name.replace_range(.., "Hadad");
    }
    check("L72", &model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__attributes_dirty__test_resetting_attribute() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Bob");
    model.restore(DirtyModel::name);
    check("L78", &model.name);
    check("L79", &!model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__attributes_dirty__test_setting_color_to_same_value_should_not_result_in_change_being_recorded(
) {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.color = text("red");
    check("L84", &model.attribute_changed(DirtyModel::color));
    model.changes_applied();
    check("L86", &!model.attribute_changed(DirtyModel::color));
    check("L87", &!model.changed());
    model.color = text("red");
    check("L89", &!model.attribute_changed(DirtyModel::color));
    check("L90", &!model.changed());
}

#[tokio::test]
async fn am__attributes_dirty__test_saving_should_reset_model_s_changed_status() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Alf");
    check("L95", &model.changed());
    model.changes_applied();
    check("L97", &!model.changed());
    check("L98", &!model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__attributes_dirty__test_saving_should_preserve_previous_changes() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Jericho Cane");
    model.changes_applied();
    check("L104", &pairs(model.previous_changes())["name"]);
}

#[tokio::test]
async fn am__attributes_dirty__test_setting_new_attributes_should_not_affect_previous_changes() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Jericho Cane");
    model.changes_applied();
    model.name = text("DudeFella ManGuy");
    check("L111", &model.attribute_previous_change(DirtyModel::name));
}

#[tokio::test]
async fn am__attributes_dirty__test_saving_should_preserve_model_s_previous_changed_status() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Jericho Cane");
    model.changes_applied();
    check(
        "L117",
        &model.attribute_previously_changed(DirtyModel::name),
    );
}

#[tokio::test]
async fn am__attributes_dirty__test_previous_value_is_preserved_when_changed_after_save() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    check("L121", &originals(&model));
    model.name = text("Paul");
    check("L123", &originals(&model));
    model.changes_applied();
    model.name = text("John");
    check("L128", &originals(&model));
}

#[tokio::test]
async fn am__attributes_dirty__test_changing_the_same_attribute_multiple_times_retains_the_correct_original_value(
) {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Otto");
    model.changes_applied();
    model.name = text("DudeFella ManGuy");
    model.name = text("Mr. Manfredgensonton");
    check("L136", &model.attribute_change(DirtyModel::name));
    check(
        "L137",
        &bind(&model.attribute_was("name").expect("an attribute")),
    );
}

#[tokio::test]
async fn am__attributes_dirty__test_using_attribute_will_change_with_a_symbol() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.size = size("1");
    check("L142", &model.attribute_changed(DirtyModel::size));
}

#[tokio::test]
async fn am__attributes_dirty__test_clear_changes_information_should_reset_all_changes() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    model.changes_applied();
    model.name = text("Bob");
    check("L151", &pairs(model.previous_changes())["name"]);
    check("L152", &originals(&model)["name"]);
    model.clear_changes();
    check("L156", &pairs(model.previous_changes()));
    check("L157", &originals(&model));
}

#[tokio::test]
async fn am__attributes_dirty__test_restore_attributes_should_restore_all_previous_data() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    model.color = text("Red");
    model.changes_applied();
    model.name = text("Bob");
    model.color = text("White");
    model.restore_all();
    check("L169", &!model.changed());
    check("L170", &model.name);
    check("L171", &model.color);
}

#[tokio::test]
async fn am__attributes_dirty__test_restore_attributes_can_restore_only_some_attributes() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    model.color = text("Red");
    model.changes_applied();
    model.name = text("Bob");
    model.color = text("White");
    model.restore(DirtyModel::name);
    check("L183", &model.changed());
    check("L184", &model.name);
    check("L185", &model.color);
}

#[tokio::test]
async fn am__attributes_dirty__test_changing_the_attribute_reports_a_change_only_when_the_cast_value_changes(
) {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.size = size("2.3");
    model.changes_applied();
    model.size = size("2.1");
    check("L193", &model.changed());
    model.size = size("5.1");
    check("L197", &model.changed());
    check("L198", &model.attribute_changed(DirtyModel::size));
    check("L199", &pairs(&model.changes()));
}
