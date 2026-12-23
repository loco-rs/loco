//! `attributes_dirty_test.rb`.

use loco_orm_conformance::prelude::*;

/// `DirtyModel`: `attribute :name, :string`, `:color, :string`, `:size, :integer`, no table.
#[model(primary_key = none)]
struct DirtyModel {
    name: Option<String>,
    color: Option<String>,
    size: Option<i64>,
}

#[tokio::test]
async fn am__attributes_dirty__test_setting_attribute_will_result_in_change() {
    let _cx = Cx::active_model().await;
    let model = DirtyModel::new();
    check("L24", &model.changes().is_empty());
    check("L25", &!model.will_save_change_to(DirtyModel::name));
    let model = model.set(DirtyModel::name, "Ringo");
    check("L27", &!model.changes().is_empty());
    check("L28", &model.will_save_change_to(DirtyModel::name));
}
