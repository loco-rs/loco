//! `store_test.rb` (D254). A `store` is a typed JSON document (`Json<T>`): an accessor is a field of
//! the document, `prefix:` / `suffix:` are the names of the methods on the model, and an overriding
//! accessor is a plain method (`models.rs`). `@john` is a `Tracked` record:
//! `@john.color = "red"` sets a `Key` of the store, and `@john.settings[:key] = value` changes the
//! document in place.
use loco_orm::prelude::*;
use loco_orm::write::tracked::Tracked;
use loco_orm::{Coded, Yaml};
use loco_orm_conformance::prelude::*;

use super::models::*;

/// `fixtures :'admin/users'` (`store_test.rb:10`).
const FIXTURES: &[&str] = &["admin/users"];

#[tokio::test]
async fn store__test_reading_store_attributes_through_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload().on(&tx).await.unwrap();
    check("L22", &john.color());
    check("L23", &john.homepage());
}

#[tokio::test]
async fn store__test_writing_store_attributes_through_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.set(StoreUser::COLOR, Some("red".to_owned()));
    john.set(StoreUser::HOMEPAGE, Some("37signals.com".to_owned()));
    check("L30", &john.color());
    check("L31", &john.homepage());
}

#[tokio::test]
async fn store__test_writing_store_attributes_does_not_update_unchanged_value() {
    let _cx = Cx::new(FIXTURES).await;
    // `Admin::User.new(homepage: nil)`, then `homepage = nil`. An absent key and a `None` field are
    // the same document (`skip_serializing_if`).
    let user = StoreUser::new()
        .set(StoreUser::HOMEPAGE, None::<String>)
        .set(StoreUser::HOMEPAGE, None::<String>);
    check("L45", &user.attribute(StoreUser::settings));
}

#[tokio::test]
async fn store__test_reading_store_attributes_through_accessors_with_prefix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload().on(&tx).await.unwrap();
    check("L49", &john.parent_name());
    check("L50", &john.parent_birthday());
    check("L51", &john.partner_name());
    check("L52", &john.partner_birthday());
}

#[tokio::test]
async fn store__test_writing_store_attributes_through_accessors_with_prefix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.set(StoreUser::PARTNER_NAME, Some("River".to_owned()));
    john.set(StoreUser::PARTNER_BIRTHDAY, Some("1999-2-11".to_owned()));
    check("L59", &john.partner_name());
    check("L60", &john.partner_birthday());
}

#[tokio::test]
async fn store__test_accessing_attributes_not_exposed_by_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.settings_mut()
        .extra
        .insert("icecream".into(), "graeters".into());
    // `@john.save` writes what changed in place.
    let john = john.change().update().on(&tx).await.unwrap();
    let john = john.reload().on(&tx).await.unwrap();
    check("L67", &john.settings_doc().extra.get("icecream").cloned());
}

#[tokio::test]
async fn store__test_updating_the_store_will_mark_it_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john.settings_doc().with_color("red");
    let change = john.change().set(StoreUser::settings, Json(doc));
    check("L84", &change.will_save_change_to(StoreUser::settings));
}

#[tokio::test]
async fn store__test_updating_the_store_populates_the_changed_array_correctly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john.settings_doc().with_color("red");
    let change = john.change().set(StoreUser::settings, Json(doc));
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
    let doc = Settings {
        color: john.color(),
        ..john.settings_doc()
    };
    let change = john.change().set(StoreUser::settings, Json(doc));
    check("L95", &!change.will_save_change_to(StoreUser::settings));
}

#[tokio::test]
async fn store__test_object_initialization_with_not_nullable_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload().on(&tx).await.unwrap();
    check("L206", &john.remember_login());
}

#[tokio::test]
async fn store__test_writing_with_not_nullable_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.set(StoreUser::REMEMBER_LOGIN, false);
    check("L211", &john.remember_login());
}

#[tokio::test]
async fn store__test_reading_store_attributes_through_accessors_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload().on(&tx).await.unwrap();
    check("L279", &john.height());
    check("L280", &john.weight());
}

#[tokio::test]
async fn store__test_writing_store_attributes_through_accessors_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.set(StoreUser::HEIGHT, Some("short".to_owned()));
    john.set(StoreUser::WEIGHT, Some("heavy".to_owned()));
    check("L287", &john.height());
    check("L288", &john.weight());
}

#[tokio::test]
async fn store__test_accessing_attributes_not_exposed_by_accessors_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.json_data_mut()
        .extra
        .insert("somestuff".into(), "somecoolstuff".into());
    // `@john.save` writes what changed in place.
    let john = john.change().update().on(&tx).await.unwrap();
    let john = john.reload().on(&tx).await.unwrap();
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
    let change = john.change().set(StoreUser::json_data, Json(doc));
    check("L300", &change.will_save_change_to(StoreUser::json_data));
}

#[tokio::test]
async fn store__test_object_initialization_with_not_nullable_column_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await.reload().on(&tx).await.unwrap();
    check("L304", &john.is_a_good_guy());
}

#[tokio::test]
async fn store__test_writing_with_not_nullable_column_encoded_with_json() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.set(StoreUser::IS_A_GOOD_GUY, false);
    check("L309", &john.is_a_good_guy());
}

#[tokio::test]
async fn store__test_yaml_coder_initializes_the_store_when_a_nil_value_is_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    // No `params` were given: the column is NULL, and the coder makes an empty store of it.
    check("L346", &serde_json::to_value(&john.params).unwrap());
}

#[tokio::test]
async fn store__test_read_store_attributes_through_accessors_with_default_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.configs_mut().two_factor_auth = Some(true);
    check("L361", &john.two_factor_auth_configs());
}

#[tokio::test]
async fn store__test_write_store_attributes_through_accessors_with_default_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.set(StoreUser::TWO_FACTOR_AUTH_CONFIGS, false);
    check("L366", &john.configs_doc().two_factor_auth);
}

#[tokio::test]
async fn store__test_read_store_attributes_through_accessors_with_custom_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.configs_mut().login_retry = Some(3);
    check("L371", &john.login_retry_config());
}

#[tokio::test]
async fn store__test_write_store_attributes_through_accessors_with_custom_suffix() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.set(StoreUser::LOGIN_RETRY_CONFIG, 5);
    check("L376", &john.configs_doc().login_retry);
}

#[tokio::test]
async fn store__test_read_accessor_without_pre_suffix_in_the_same_store_as_other_pre_suffixed_accessors_still_works(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.configs_mut().secret_question = Some("What is your high school?".into());
    check("L381", &john.secret_question());
}

#[tokio::test]
async fn store__test_write_accessor_without_pre_suffix_in_the_same_store_as_other_pre_suffixed_accessors_still_works(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.set(
        StoreUser::SECRET_QUESTION,
        Some("What was the Rails version when you first worked on it?".to_owned()),
    );
    check("L386", &john.configs_doc().secret_question);
}

#[tokio::test]
async fn store__test_updating_the_store_will_mark_accessor_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john.settings_doc().with_color("red");
    let change = john.change().set(StoreUser::settings, Json(doc));
    check("L100", &change.will_save_change_to_key(StoreUser::COLOR));
}

#[tokio::test]
async fn store__test_new_record_and_no_accessors_changes() {
    let _cx = Cx::new(FIXTURES).await;
    let user = StoreUser::new();
    check("L105", &user.will_save_change_to_key(StoreUser::COLOR));
    check("L106", &user.attribute_was_key(StoreUser::COLOR));
    check("L107", &user.attribute_change_key(StoreUser::COLOR));

    let user = user.set(
        StoreUser::settings,
        Json(Settings::default().with_color("red")),
    );
    check("L110", &user.will_save_change_to_key(StoreUser::COLOR));
    check("L111", &user.attribute_was_key(StoreUser::COLOR));
    let change = user.attribute_change_key(StoreUser::COLOR);
    check("L112", &change.and_then(|c| c.1));
}

#[tokio::test]
async fn store__test_updating_the_store_won_t_mark_accessor_as_changed_if_the_whole_store_was_updated(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    // `@john.settings = { color: @john.color, some: "thing" }`
    let mut doc = Settings {
        color: john.color(),
        ..Settings::default()
    };
    doc.extra.insert("some".into(), "thing".into());
    let change = john.change().set(StoreUser::settings, Json(doc));
    check("L117", &change.will_save_change_to(StoreUser::settings));
    check("L118", &change.will_save_change_to_key(StoreUser::COLOR));
}

#[tokio::test]
async fn store__test_updating_the_store_and_changing_it_back_won_t_mark_accessor_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let change = john.clone().change().set(
        StoreUser::settings,
        Json(john.settings_doc().with_color("red")),
    );
    check("L123", &change.attribute_was_key(StoreUser::COLOR));
    let change = change.set(
        StoreUser::settings,
        Json(john.settings_doc().with_color("black")),
    );
    check("L125", &!change.will_save_change_to(StoreUser::settings));
    check("L126", &!change.will_save_change_to_key(StoreUser::COLOR));
}

#[tokio::test]
async fn store__test_updating_the_store_populates_the_accessor_changed_array_correctly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john.settings_doc().with_color("red");
    let change = john.change().set(StoreUser::settings, Json(doc));
    check("L131", &change.attribute_was_key(StoreUser::COLOR));
    let (was, now) = change
        .attribute_change_key(StoreUser::COLOR)
        .expect("color change");
    check("L132", &was);
    check("L133", &now);
}

#[tokio::test]
async fn store__test_updating_the_store_won_t_mark_accessor_as_changed_if_the_value_isn_t_changed()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    // `@john.color = @john.color`
    let doc = Settings {
        color: john.color(),
        ..john.settings_doc()
    };
    let change = john.change().set(StoreUser::settings, Json(doc));
    check("L138", &change.will_save_change_to_key(StoreUser::COLOR));
}

#[tokio::test]
async fn store__test_changing_one_accessor_does_not_report_a_change_for_a_sibling_accessor() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = john
        .settings_doc()
        .with_homepage(Some("http://www.example.com"));
    let john = john
        .change()
        .set(StoreUser::settings, Json(doc))
        .update()
        .on(&tx)
        .await
        .unwrap();

    let doc = john.settings_doc().with_color("red");
    let change = john.change().set(StoreUser::settings, Json(doc));
    check("L146", &change.will_save_change_to_key(StoreUser::COLOR));
    check("L147", &change.will_save_change_to_key(StoreUser::HOMEPAGE));
    check("L148", &change.attribute_change_key(StoreUser::HOMEPAGE));

    let saved = change.update_saved().on(&tx).await.unwrap();
    check("L151", &saved.saved_change_to_key(StoreUser::COLOR));
    check("L152", &saved.saved_key_change(StoreUser::HOMEPAGE));
}

#[tokio::test]
async fn store__test_nullifying_the_store_mark_accessor_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let change = john
        .change()
        .set(StoreUser::settings, None::<Json<Settings>>);
    check("L158", &change.will_save_change_to_key(StoreUser::COLOR));
    check("L159", &change.attribute_was_key(StoreUser::COLOR));
    check("L160", &change.attribute_change_key(StoreUser::COLOR));
}

#[tokio::test]
async fn store__test_dirty_methods_for_suffixed_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    // `@john.configs[:two_factor_auth] = true`
    john.configs_mut().two_factor_auth = Some(true);
    check(
        "L165",
        &john.attribute_changed_key(StoreUser::TWO_FACTOR_AUTH_CONFIGS),
    );
    check(
        "L166",
        &john.attribute_was_key(StoreUser::TWO_FACTOR_AUTH_CONFIGS),
    );
    check(
        "L167",
        &john.attribute_change_key(StoreUser::TWO_FACTOR_AUTH_CONFIGS),
    );
}

#[tokio::test]
async fn store__test_dirty_methods_for_prefixed_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    // `@john.spouse[:name] = "Lena"`
    john.spouse_mut().name = Some("Lena".into());
    check("L172", &john.attribute_changed_key(StoreUser::PARTNER_NAME));
    check("L173", &john.attribute_was_key(StoreUser::PARTNER_NAME));
    check("L174", &john.attribute_change_key(StoreUser::PARTNER_NAME));
}

#[tokio::test]
async fn store__test_saved_changes_tracking_for_accessors() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut john = Tracked::new(john(&tx).await);
    john.spouse_mut().name = Some("Lena".into());
    check("L179", &john.attribute_changed_key(StoreUser::PARTNER_NAME));

    let saved = john.change().update_saved().on(&tx).await.unwrap();
    let john = Tracked::new(saved.clone());
    check("L182", &john.attribute_change_key(StoreUser::PARTNER_NAME));
    check("L183", &saved.saved_change_to_key(StoreUser::PARTNER_NAME));
    check("L184", &saved.saved_key_change(StoreUser::PARTNER_NAME));
    check("L185", &saved.key_before_last_save(StoreUser::PARTNER_NAME));
}

#[tokio::test]
async fn store__test_saved_changes_tracking_for_accessors_with_json_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    let doc = JsonOptions {
        enable_friend_requests: Some(true),
    };
    let change = john.change().set(StoreUser::json_options, Json(doc));
    check(
        "L193",
        &change.will_save_change_to_key(StoreUser::ENABLE_FRIEND_REQUESTS),
    );

    let saved = change.update_saved().on(&tx).await.unwrap();
    let john = saved.clone();
    check(
        "L196",
        &john
            .clone()
            .change()
            .attribute_change_key(StoreUser::ENABLE_FRIEND_REQUESTS),
    );
    check(
        "L197",
        &saved.saved_change_to_key(StoreUser::ENABLE_FRIEND_REQUESTS),
    );
    check(
        "L198",
        &saved.saved_key_change(StoreUser::ENABLE_FRIEND_REQUESTS),
    );
    // A second change, to test `key_before_last_save`.
    let doc = JsonOptions {
        enable_friend_requests: Some(false),
    };
    let saved = john
        .change()
        .set(StoreUser::json_options, Json(doc))
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L202",
        &saved.key_before_last_save(StoreUser::ENABLE_FRIEND_REQUESTS),
    );
}

#[tokio::test]
async fn store__test_serialize_stored_nested_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let user = jamis(&tx).await;
    let color = std::collections::BTreeMap::from([("jenny".to_owned(), "blue".to_owned())]);
    let settings = NestedSettings {
        color: Some(color),
        homepage: Some("rails".to_owned()),
    };
    let user = user
        .change()
        .set(NestedStoreUser::settings, Coded::<Yaml<_>>(settings))
        .update()
        .on(&tx)
        .await
        .unwrap();
    loco_orm_conformance::oracle::unchecked("L240", &["assert_equal"], ONE_KIND_OF_KEY);
    let document = serde_json::to_value(&user.settings).unwrap();
    check("L241", &document["color"]["jenny"]);
    check("L242", &user.color().and_then(|c| c.get("jenny").cloned()));
}

#[tokio::test]
async fn store__test_store_takes_precedence_when_updating_store_and_accessor() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let user = jamis(&tx).await;
    // `update(settings: { homepage: "rails" }, homepage: "not rails")`: Rails assigns a Hash after the
    // other values, whatever their order. `.set` assigns in the order of the calls.
    let store = NestedSettings {
        homepage: Some("rails".to_owned()),
        ..NestedSettings::default()
    };
    let user = user
        .change()
        .set(NestedStoreUser::HOMEPAGE, Some("not rails".to_owned()))
        .set(NestedStoreUser::settings, Coded::<Yaml<_>>(store))
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L249", &user.settings_doc().homepage);
    check("L250", &user.homepage());
}

/// `Model.stored_attributes[column]`: the keys listed for one store column, as symbols.
fn stored_keys(
    all: Vec<(&'static str, &'static [&'static str])>,
    column: &str,
) -> Vec<loco_orm_conformance::mig::Sym> {
    all.into_iter()
        .filter(|(c, _)| *c == column)
        .flat_map(|(_, keys)| keys.iter().copied())
        .map(loco_orm_conformance::mig::Sym::new)
        .collect()
}

#[tokio::test]
async fn store__test_all_stored_attributes_are_returned() {
    let _cx = Cx::new(FIXTURES).await;
    check(
        "L313",
        &stored_keys(StoreUser::stored_attributes(), "settings"),
    );
}

#[tokio::test]
async fn store__test_stored_attributes_are_tracked_per_class() {
    let _cx = Cx::new(FIXTURES).await;
    check(
        "L324",
        &stored_keys(StoreFirst::stored_attributes(), "data"),
    );
    check(
        "L325",
        &stored_keys(StoreSecond::stored_attributes(), "data"),
    );
}

#[tokio::test]
async fn store__test_prefix_suffix_do_not_affect_stored_attributes() {
    let _cx = Cx::new(FIXTURES).await;
    check(
        "L390",
        &stored_keys(StoreUser::stored_attributes(), "configs"),
    );
}

#[tokio::test]
async fn store__test_stored_attributes_are_tracked_per_subclass() {
    let _cx = Cx::new(FIXTURES).await;
    check(
        "L339",
        &stored_keys(StoreFirst::stored_attributes(), "data"),
    );
    check("L340", &stored_keys(StoreSub2::stored_attributes(), "data"));
    check("L341", &stored_keys(StoreSub3::stored_attributes(), "data"));
    check(
        "L342",
        &stored_keys(StoreFirst::stored_attributes(), "data"),
    );
}

/// `serialize :preferences` with an accessor of a text, as this row assigns one.
#[model(table_name = "admin_users")]
pub struct PreferencesUser {
    pub id: Id<PreferencesUser>,
    #[column(default)]
    pub preferences: Option<Json<TextPreferences>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TextPreferences {
    pub remember_login: Option<String>,
}

#[tokio::test]
async fn store__test_reading_store_attributes_with_indifferent_access() {
    let _cx = Cx::new(FIXTURES).await;
    // Rails assigns a Hash with a String key, then one with a Symbol key. A key of a document is one text either way.
    for (key, answer) in [("L36", "yes"), ("L39", "no")] {
        let hash = std::collections::BTreeMap::from([("remember_login", answer)]);
        let document: TextPreferences =
            serde_json::from_value(serde_json::to_value(hash).unwrap()).unwrap();
        let john = PreferencesUser::new().set(PreferencesUser::preferences, Json(document));
        let read = john.attribute(PreferencesUser::preferences).unwrap();
        check(key, &read.0.remember_login);
    }
}

/// Why `instance_of?(HashWithIndifferentAccess)` has no check.
const ONE_KIND_OF_KEY: &str =
    "a document's keys are texts: there is no second kind of key, and no class that makes two kinds alike";

#[tokio::test]
async fn store__test_preserve_store_attributes_data_in_hashwithindifferentaccess_format_without_any_conversion(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let john = john(&tx).await;
    // `@john.json_data = HashWithIndifferentAccess.new(:height => "tall", "weight" => "heavy")`
    let given: JsonData =
        serde_json::from_value(serde_json::json!({ "height": "tall", "weight": "heavy" })).unwrap();
    let john = john
        .change()
        .set(StoreUser::json_data, Json(given))
        .update()
        .on(&tx)
        .await
        .unwrap();
    // `@john.height = "low"`: one key changes, the other stays.
    let mut data = john.json_data.clone().unwrap().0;
    data.height = Some("low".to_owned());
    let john = john
        .change()
        .set(StoreUser::json_data, Json(data))
        .update()
        .on(&tx)
        .await
        .unwrap();
    loco_orm_conformance::oracle::unchecked("L229", &["assert_equal"], ONE_KIND_OF_KEY);
    let document = serde_json::to_value(&john.json_data).unwrap();
    for (key, name) in [
        ("L230", "height"),
        ("L231", "height"),
        ("L232", "weight"),
        ("L233", "weight"),
    ] {
        check(key, &document[name]);
    }
}

/// `store :settings`, whose fixture was written by Rails: YAML with the Symbol key `:symbol` and the String key `string`.
/// A field takes both spellings of its key.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FixtureSettings {
    #[serde(alias = ":symbol")]
    pub symbol: String,
    pub string: String,
}

#[model(table_name = "admin_users")]
pub struct FixtureUser {
    pub id: Id<FixtureUser>,
    pub name: Option<String>,
    pub settings: Option<loco_orm::Coded<loco_orm::Yaml<FixtureSettings>>>,
    pub json_data: Option<Json<JsonData>>,
}

#[tokio::test]
async fn store__test_convert_store_attributes_from_hash_to_hashwithindifferentaccess_saving_the_data_and_access_attributes_indifferently(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let user = FixtureUser::find_by(FixtureUser::name.eq("Jamis"))
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `user.settings[:symbol]`, `["symbol"]`, `[:string]` and `["string"]`.
    let read = |user: &FixtureUser, keys: [&str; 4]| {
        let settings = &user.settings.as_ref().unwrap().0;
        check(keys[0], &settings.symbol);
        check(keys[1], &settings.symbol);
        check(keys[2], &settings.string);
        check(keys[3], &settings.string);
    };
    read(&user, ["L255", "L256", "L257", "L258"]);
    loco_orm_conformance::oracle::unchecked("L259", &["assert_equal"], ONE_KIND_OF_KEY);
    // `user.height = "low"`, an accessor of another store. The settings are written again too.
    let data = JsonData {
        height: Some("low".to_owned()),
        ..JsonData::default()
    };
    let settings = user.settings.clone();
    let user = user
        .change()
        .set(FixtureUser::json_data, Json(data))
        .set(FixtureUser::settings, settings)
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    read(&user, ["L262", "L263", "L264", "L265"]);
    loco_orm_conformance::oracle::unchecked("L266", &["assert_equal"], ONE_KIND_OF_KEY);
}
