//! `store_test.rb` (D254). A `store` is a typed JSON document (`Json<T>`): an accessor is a field of
//! the document, `prefix:` / `suffix:` are the names of the methods on the model, and an overriding
//! accessor is a plain method (`models.rs`). `@john.color = "red"` is a changeset of the store
//! column written and reloaded; reads are the model's accessors.
use loco_orm::prelude::*;
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

use super::models::*;

/// `fixtures :'admin/users'` (`store_test.rb:10`).
const FIXTURES: &[&str] = &["admin/users"];

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

#[tokio::test]
async fn store__test_reading_store_attributes_through_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload(&tx).await.unwrap();
    check("L22", &john.color());
    check("L23", &john.homepage());
}

#[tokio::test]
async fn store__test_writing_store_attributes_through_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john
        .settings_doc()
        .with_color("red")
        .with_homepage(Some("37signals.com"));
    let john = john.change().settings(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L30", &john.color());
    check("L31", &john.homepage());
}

#[tokio::test]
async fn store__test_writing_store_attributes_does_not_update_unchanged_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Admin::User.new(homepage: nil)` then `homepage = nil`: the store stays empty.
    let doc = Settings::default().with_homepage(None).with_homepage(None);
    // The columns default to `''`, which Rails' `Coder#load` reads as an empty hash; a `Json` column
    // does not decode `''`, so the two coder columns are written as empty documents.
    let user = StoreUser::new()
        .settings(Json(doc))
        .preferences(Json(Preferences::default()))
        .json_data_empty(Json(JsonDataEmpty::default()))
        .create(&tx)
        .await
        .unwrap();
    let user = user.reload(&tx).await.unwrap();
    check("L45", &serde_json::to_value(user.settings_doc()).unwrap());
}

#[tokio::test]
async fn store__test_reading_store_attributes_through_accessors_with_prefix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload(&tx).await.unwrap();
    check("L49", &john.parent_name());
    check("L50", &john.parent_birthday());
    check("L51", &john.partner_name());
    check("L52", &john.partner_birthday());
}

#[tokio::test]
async fn store__test_writing_store_attributes_through_accessors_with_prefix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Spouse {
        name: Some("River".into()),
        birthday: Some("1999-2-11".into()),
    };
    let john = john.change().spouse(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L59", &john.partner_name());
    check("L60", &john.partner_birthday());
}

#[tokio::test]
async fn store__test_accessing_attributes_not_exposed_by_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let mut doc = john.settings_doc();
    doc.extra.insert("icecream".into(), "graeters".into());
    let id = john.id;
    john.change().settings(Json(doc)).update(&tx).await.unwrap();
    let john = StoreUser::find(id, &tx).await.unwrap();
    check("L67", &john.settings_doc().extra.get("icecream").cloned());
}

#[tokio::test]
async fn store__test_overriding_a_read_accessor() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john.settings_doc();
    let doc = Settings {
        phone_number: Some("1234567890".into()),
        ..doc
    };
    let john = john.change().settings(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L73", &john.phone_number());
}

#[tokio::test]
async fn store__test_overriding_a_read_accessor_using_super() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Settings {
        color: None,
        ..john.settings_doc()
    };
    let john = john.change().settings(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L79", &john.color());
}

#[tokio::test]
async fn store__test_updating_the_store_will_mark_it_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john.settings_doc().with_color("red");
    let change = john.change().settings(Json(doc));
    check("L84", &change.will_save_change_to(StoreUser::settings));
}

#[tokio::test]
async fn store__test_updating_the_store_populates_the_changed_array_correctly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john.settings_doc().with_color("red");
    let change = john.change().settings(Json(doc));
    let (was, now) = change
        .attribute_change(StoreUser::settings)
        .expect("settings change");
    check("L89", &was.and_then(|j| j.0.color));
    check("L90", &now.and_then(|j| j.0.color));
}

#[tokio::test]
async fn store__test_updating_the_store_won_t_mark_it_as_changed_if_an_attribute_isn_t_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    // `@john.color = @john.color`
    let doc = john.settings_doc().with_color(&john.color());
    let change = john.change().settings(Json(doc));
    check("L95", &!change.will_save_change_to(StoreUser::settings));
}

#[tokio::test]
async fn store__test_object_initialization_with_not_nullable_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload(&tx).await.unwrap();
    check("L206", &john.remember_login());
}

#[tokio::test]
async fn store__test_writing_with_not_nullable_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Preferences {
        remember_login: Some(false),
    };
    let john = john
        .change()
        .preferences(Json(doc))
        .update(&tx)
        .await
        .unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L211", &john.remember_login());
}

#[tokio::test]
async fn store__test_overriding_a_write_accessor() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john
        .settings_doc()
        .with_phone_number(Some("(123) 456-7890"));
    let john = john.change().settings(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L217", &john.settings_doc().phone_number);
}

#[tokio::test]
async fn store__test_overriding_a_write_accessor_using_super() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john.settings_doc().with_color("yellow");
    let john = john.change().settings(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L223", &john.color());
}

#[tokio::test]
async fn store__test_reading_store_attributes_through_accessors_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload(&tx).await.unwrap();
    check("L279", &john.height());
    check("L280", &john.weight());
}

#[tokio::test]
async fn store__test_writing_store_attributes_through_accessors_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = JsonData {
        height: Some("short".into()),
        weight: Some("heavy".into()),
        ..john.json_data_doc()
    };
    let john = john
        .change()
        .json_data(Json(doc))
        .update(&tx)
        .await
        .unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L287", &john.height());
    check("L288", &john.weight());
}

#[tokio::test]
async fn store__test_accessing_attributes_not_exposed_by_accessors_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let mut doc = john.json_data_doc();
    doc.extra.insert("somestuff".into(), "somecoolstuff".into());
    let id = john.id;
    john.change()
        .json_data(Json(doc))
        .update(&tx)
        .await
        .unwrap();
    let john = StoreUser::find(id, &tx).await.unwrap();
    check(
        "L295",
        &john.json_data_doc().extra.get("somestuff").cloned(),
    );
}

#[tokio::test]
async fn store__test_updating_the_store_will_mark_it_as_changed_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = JsonData {
        height: Some("short".into()),
        ..john.json_data_doc()
    };
    let change = john.change().json_data(Json(doc));
    check("L300", &change.will_save_change_to(StoreUser::json_data));
}

#[tokio::test]
async fn store__test_object_initialization_with_not_nullable_column_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload(&tx).await.unwrap();
    check("L304", &john.is_a_good_guy());
}

#[tokio::test]
async fn store__test_writing_with_not_nullable_column_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = JsonDataEmpty {
        is_a_good_guy: Some(false),
    };
    let john = john
        .change()
        .json_data_empty(Json(doc))
        .update(&tx)
        .await
        .unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L309", &john.is_a_good_guy());
}

#[tokio::test]
async fn store__test_yaml_coder_initializes_the_store_when_a_nil_value_is_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload(&tx).await.unwrap();
    check("L346", &serde_json::to_value(john.params_doc()).unwrap());
}

#[tokio::test]
async fn store__test_read_store_attributes_through_accessors_with_default_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Configs {
        two_factor_auth: Some(true),
        ..john.configs_doc()
    };
    let john = john.change().configs(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L361", &john.two_factor_auth_configs());
}

#[tokio::test]
async fn store__test_write_store_attributes_through_accessors_with_default_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Configs {
        two_factor_auth: Some(false),
        ..john.configs_doc()
    };
    let john = john.change().configs(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L366", &john.configs_doc().two_factor_auth);
}

#[tokio::test]
async fn store__test_read_store_attributes_through_accessors_with_custom_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Configs {
        login_retry: Some(3),
        ..john.configs_doc()
    };
    let john = john.change().configs(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L371", &john.login_retry_config());
}

#[tokio::test]
async fn store__test_write_store_attributes_through_accessors_with_custom_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Configs {
        login_retry: Some(5),
        ..john.configs_doc()
    };
    let john = john.change().configs(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L376", &john.configs_doc().login_retry);
}

#[tokio::test]
async fn store__test_read_accessor_without_pre_suffix_in_the_same_store_as_other_pre_suffixed_accessors_still_works(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Configs {
        secret_question: Some("What is your high school?".into()),
        ..john.configs_doc()
    };
    let john = john.change().configs(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L381", &john.secret_question());
}

#[tokio::test]
async fn store__test_write_accessor_without_pre_suffix_in_the_same_store_as_other_pre_suffixed_accessors_still_works(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = Configs {
        secret_question: Some("What was the Rails version when you first worked on it?".into()),
        ..john.configs_doc()
    };
    let john = john.change().configs(Json(doc)).update(&tx).await.unwrap();
    let john = john.reload(&tx).await.unwrap();
    check("L386", &john.configs_doc().secret_question);
}

#[tokio::test]
async fn store__test_updating_the_store_will_mark_accessor_as_changed() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_new_record_and_no_accessors_changes() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_updating_the_store_won_t_mark_accessor_as_changed_if_the_whole_store_was_updated(
) {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_updating_the_store_and_changing_it_back_won_t_mark_accessor_as_changed() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_updating_the_store_populates_the_accessor_changed_array_correctly() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_updating_the_store_won_t_mark_accessor_as_changed_if_the_value_isn_t_changed()
{
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_changing_one_accessor_does_not_report_a_change_for_a_sibling_accessor() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_nullifying_the_store_mark_accessor_as_changed() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_dirty_methods_for_suffixed_accessors() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_dirty_methods_for_prefixed_accessors() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_saved_changes_tracking_for_accessors() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}

#[tokio::test]
async fn store__test_saved_changes_tracking_for_accessors_with_json_column() {
    if gap("store-accessor-dirty") {
        return;
    }
    unreachable!("known gap: store-accessor-dirty");
}
