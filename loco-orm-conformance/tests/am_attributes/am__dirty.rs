//! `dirty_test.rb`: `Tracked` holds the model that is changed in place.
#![allow(
    clippy::unnecessary_wraps,
    reason = "the callback or column type gives the signature"
)]
use loco_orm::types::Bind;
use loco_orm::write::tracked::Tracked;
use loco_orm::{to_json_list, Serializable, Spec};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::bind;
use serde_json::Value;

/// `DirtyModel`: `name`, `color`, `size` and `status`, which `initialize` sets.
#[derive(serde::Serialize)]
#[model(primary_key = none)]
struct DirtyModel {
    name: Option<String>,
    color: Option<String>,
    size: Option<i64>,
    status: Option<String>,
}

/// `@model = DirtyModel.new`.
fn new_model() -> Tracked<DirtyModel> {
    Tracked::new(DirtyModel {
        name: None,
        color: None,
        size: None,
        status: text("initialized"),
    })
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

#[tokio::test]
async fn am__dirty__test_setting_attribute_will_result_in_change() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    check("L51", &!model.changed());
    check("L52", &!model.attribute_changed(DirtyModel::name));
    model.name = text("Ringo");
    check("L54", &model.changed());
    check("L55", &model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__dirty__test_list_of_changed_attribute_keys() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    check("L59", &model.changed_names());
    model.name = text("Paul");
    check("L61", &model.changed_names());
}

#[tokio::test]
async fn am__dirty__test_changes_to_attribute_values() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    check("L65", &model.attribute_change(DirtyModel::name));
    model.name = text("John");
    check("L67", &model.attribute_change(DirtyModel::name));
}

#[tokio::test]
async fn am__dirty__test_checking_if_an_attribute_has_changed_to_a_particular_value() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Ringo");
    let change = model.attribute_change(DirtyModel::name);
    let (from, to) = change.expect("the name changed");
    let (nil, ringo, pete) = (None, text("Ringo"), text("Pete"));
    check("L72", &(from == nil && to == ringo));
    check("L73", &(from == pete && to == ringo));
    check("L74", &(to == ringo));
    check("L75", &(to == pete));
    check("L76", &(from == nil));
    check("L77", &(from == pete));
}

#[tokio::test]
async fn am__dirty__test_changes_accessible_through_both_strings_and_symbols() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("David");
    check("L82", &model.attribute_change(DirtyModel::name));
    check("L83", &pairs(&model.changes())["name"]);
}

#[tokio::test]
async fn am__dirty__test_be_consistent_with_symbols_arguments_after_the_changes_are_applied() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("David");
    check("L88", &model.attribute_changed(DirtyModel::name));
    model.changes_applied();
    model.name = text("Rafael");
    check("L91", &model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__dirty__test_resetting_attribute() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Bob");
    model.restore(DirtyModel::name);
    check("L107", &model.name);
    check("L108", &!model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__dirty__test_setting_color_to_same_value_should_not_result_in_change_being_recorded() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.color = text("red");
    check("L113", &model.attribute_changed(DirtyModel::color));
    model.changes_applied();
    check("L115", &!model.attribute_changed(DirtyModel::color));
    check("L116", &!model.changed());
    model.color = text("red");
    check("L118", &!model.attribute_changed(DirtyModel::color));
    check("L119", &!model.changed());
}

#[tokio::test]
async fn am__dirty__test_saving_should_reset_model_s_changed_status() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Alf");
    check("L124", &model.changed());
    model.changes_applied();
    check("L126", &!model.changed());
    check("L127", &!model.attribute_changed(DirtyModel::name));
}

#[tokio::test]
async fn am__dirty__test_saving_should_preserve_previous_changes() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Jericho Cane");
    model.status = text("waiting");
    model.changes_applied();
    check("L134", &pairs(model.previous_changes())["name"]);
    check("L135", &pairs(model.previous_changes())["status"]);
}

#[tokio::test]
async fn am__dirty__test_setting_new_attributes_should_not_affect_previous_changes() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Jericho Cane");
    model.status = text("waiting");
    model.changes_applied();
    model.name = text("DudeFella ManGuy");
    model.status = text("finished");
    check("L144", &model.attribute_previous_change(DirtyModel::name));
    check("L145", &pairs(model.previous_changes())["status"]);
}

#[tokio::test]
async fn am__dirty__test_saving_should_preserve_model_s_previous_changed_status() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Jericho Cane");
    model.changes_applied();
    check(
        "L151",
        &model.attribute_previously_changed(DirtyModel::name),
    );
}

#[tokio::test]
async fn am__dirty__test_checking_if_an_attribute_was_previously_changed_to_a_particular_value() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Ringo");
    model.changes_applied();
    let change = model.attribute_previous_change(DirtyModel::name);
    let (from, to) = change.expect("the name changed");
    let (nil, ringo, pete) = (None, text("Ringo"), text("Pete"));
    check("L157", &(from == nil && to == ringo));
    check("L158", &(from == pete && to == ringo));
    check("L159", &(to == ringo));
    check("L160", &(to == pete));
    check("L161", &(from == nil));
    check("L162", &(from == pete));
}

#[tokio::test]
async fn am__dirty__test_previous_value_is_preserved_when_changed_after_save() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    check("L166", &originals(&model));
    model.name = text("Paul");
    model.status = text("waiting");
    check("L169", &originals(&model));
    model.changes_applied();
    model.name = text("John");
    model.status = text("finished");
    check("L175", &originals(&model));
}

#[tokio::test]
async fn am__dirty__test_changing_the_same_attribute_multiple_times_retains_the_correct_original_value(
) {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Otto");
    model.status = text("waiting");
    model.changes_applied();
    model.name = text("DudeFella ManGuy");
    model.name = text("Mr. Manfredgensonton");
    model.status = text("processing");
    model.status = text("finished");
    check("L186", &model.attribute_change(DirtyModel::name));
    check("L187", &model.attribute_change(DirtyModel::status));
    check(
        "L188",
        &bind(&model.attribute_was("name").expect("an attribute")),
    );
}

#[tokio::test]
async fn am__dirty__test_using_attribute_will_change_with_a_symbol() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    // `def size=(val)` calls `attribute_will_change!(:size)`; the value alone would also be a change, so the
    // mark is made over the value the model already has.
    model.will_change(DirtyModel::size);
    check("L193", &model.attribute_changed(DirtyModel::size));
}

#[tokio::test]
async fn am__dirty__test_clear_changes_information_should_reset_all_changes() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    model.changes_applied();
    model.name = text("Bob");
    check("L202", &pairs(model.previous_changes())["name"]);
    check("L203", &originals(&model)["name"]);
    model.clear_changes();
    check("L207", &pairs(model.previous_changes()));
    check("L208", &originals(&model));
}

#[tokio::test]
async fn am__dirty__test_restore_attributes_should_restore_all_previous_data() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    model.color = text("Red");
    model.changes_applied();
    model.name = text("Bob");
    model.color = text("White");
    model.restore_all();
    check("L220", &!model.changed());
    check("L221", &model.name);
    check("L222", &model.color);
}

#[tokio::test]
async fn am__dirty__test_restore_attributes_can_restore_only_some_attributes() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    model.color = text("Red");
    model.changes_applied();
    model.name = text("Bob");
    model.color = text("White");
    model.restore(DirtyModel::name);
    check("L234", &model.changed());
    check("L235", &model.name);
    check("L236", &model.color);
}

#[tokio::test]
async fn am__dirty__test_to_json_should_work_on_model() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    let json = Serializable::new(&*model).to_json();
    check("L245", &json);
}

#[tokio::test]
async fn am__dirty__test_to_json_should_work_on_model_with_except_string_option() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    let json = Serializable::new(&*model)
        .except(DirtyModel::name)
        .to_json();
    check("L250", &json);
}

#[tokio::test]
async fn am__dirty__test_to_json_should_work_on_model_with_except_array_option() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    let model = model.into_record();
    let spec = Spec::new().except(DirtyModel::name);
    let json = to_json_list(&[model], &spec, None).map(|list| list[1..list.len() - 1].to_owned());
    check("L255", &json);
}

#[tokio::test]
async fn am__dirty__test_to_json_should_work_on_model_after_save() {
    let _cx = Cx::active_model().await;
    let mut model = new_model();
    model.name = text("Dmitry");
    model.changes_applied();
    let json = Serializable::new(&*model).to_json();
    check("L261", &json);
}
