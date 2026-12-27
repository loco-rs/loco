//! `Admin::User` (`models/admin/user.rb`): a `store` is a typed JSON document, its accessors are
//! fields, `prefix:` / `suffix:` are the field names, and the overriding accessors are methods.
use std::collections::BTreeMap;

use loco_orm::prelude::*;
use loco_orm::write::dirty::Writes;
use loco_orm::{Coded, Key, Primary, Yaml};
use serde::{Deserialize, Serialize};

/// Keys the accessors do not expose (`@john.settings[:icecream] = ..`).
type Extra = BTreeMap<String, String>;

/// `store :settings, accessors: [:color, :homepage]` and `store_accessor :settings, :favorite_food`,

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite_food: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// `store :parent, accessors: [:birthday, :name], prefix: true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birthday: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `store :spouse, accessors: [:birthday], prefix: :partner` and `store_accessor :spouse, :name`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spouse {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub birthday: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `store :configs` with `secret_question`, `two_factor_auth` (suffix: true) and `login_retry`
/// (suffix: :config).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Configs {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secret_question: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub two_factor_auth: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_retry: Option<i64>,
}

/// `serialize :preferences` with `store_accessor :preferences, :remember_login`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remember_login: Option<bool>,
}

/// `store :json_data, accessors: [:height, :weight]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsonData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// `store :json_data_empty, accessors: [:is_a_good_guy]`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsonDataEmpty {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_a_good_guy: Option<bool>,
}

/// `store :params, accessors: [:token], coder: YAML`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Params {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
}

/// `store_accessor :json_options, :enable_friend_requests`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsonOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enable_friend_requests: Option<bool>,
}

/// `Admin::User` over `admin_users`.
#[model(table_name = "admin_users")]
pub struct StoreUser {
    pub id: Id<StoreUser>,
    pub name: Option<String>,
    #[column(stored(color, homepage, favorite_food))]
    pub settings: Option<Json<Settings>>,
    pub parent: Option<Json<Parent>>,
    pub spouse: Option<Json<Spouse>>,
    #[column(stored(secret_question, two_factor_auth, login_retry))]
    pub configs: Option<Json<Configs>>,
    #[column(default)]
    pub preferences: Option<Json<Preferences>>,
    pub json_data: Option<Json<JsonData>>,
    #[column(default)]
    pub json_data_empty: Option<Json<JsonDataEmpty>>,
    pub params: Option<Coded<Yaml<Params>>>,
    pub json_options: Option<Json<JsonOptions>>,
}
loco_orm_conformance::ser_model!(StoreUser);

/// The store accessors' writers and dirty methods (`color=`, `color_changed?`, `color_was`, `color_change`,
/// `saved_change_to_color`, `color_before_last_save`): a typed key of the document, named as Rails names the accessor.
impl StoreUser {
    pub const COLOR: Key<Self, Settings, Option<String>, Writes> =
        Key::new(Self::settings, |s| s.color.clone()).writes(|s, v| s.color = v);
    pub const HOMEPAGE: Key<Self, Settings, Option<String>, Writes> =
        Key::new(Self::settings, |s| s.homepage.clone()).writes(|s, v| s.homepage = v);
    pub const SECRET_QUESTION: Key<Self, Configs, Option<String>, Writes> =
        Key::new(Self::configs, |s| s.secret_question.clone()).writes(|s, v| s.secret_question = v);
    pub const TWO_FACTOR_AUTH_CONFIGS: Key<Self, Configs, Option<bool>, Writes> =
        Key::new(Self::configs, |s| s.two_factor_auth).writes(|s, v| s.two_factor_auth = v);
    pub const LOGIN_RETRY_CONFIG: Key<Self, Configs, Option<i64>, Writes> =
        Key::new(Self::configs, |s| s.login_retry).writes(|s, v| s.login_retry = v);
    pub const PARTNER_NAME: Key<Self, Spouse, Option<String>, Writes> =
        Key::new(Self::spouse, |s| s.name.clone()).writes(|s, v| s.name = v);
    pub const PARTNER_BIRTHDAY: Key<Self, Spouse, Option<String>, Writes> =
        Key::new(Self::spouse, |s| s.birthday.clone()).writes(|s, v| s.birthday = v);
    pub const REMEMBER_LOGIN: Key<Self, Preferences, Option<bool>, Writes> =
        Key::new(Self::preferences, |s| s.remember_login).writes(|s, v| s.remember_login = v);
    pub const HEIGHT: Key<Self, JsonData, Option<String>, Writes> =
        Key::new(Self::json_data, |s| s.height.clone()).writes(|s, v| s.height = v);
    pub const WEIGHT: Key<Self, JsonData, Option<String>, Writes> =
        Key::new(Self::json_data, |s| s.weight.clone()).writes(|s, v| s.weight = v);
    pub const IS_A_GOOD_GUY: Key<Self, JsonDataEmpty, Option<bool>, Writes> =
        Key::new(Self::json_data_empty, |s| s.is_a_good_guy).writes(|s, v| s.is_a_good_guy = v);
    pub const ENABLE_FRIEND_REQUESTS: Key<Self, JsonOptions, Option<bool>, Writes> =
        Key::new(Self::json_options, |s| s.enable_friend_requests)
            .writes(|s, v| s.enable_friend_requests = v);
}

impl Settings {
    /// `color = value`: the `color` key of the document.
    pub fn with_color(mut self, value: &str) -> Self {
        self.color = Some(value.to_owned());
        self
    }

    /// `homepage = value`.
    pub fn with_homepage(mut self, value: Option<&str>) -> Self {
        self.homepage = value.map(str::to_owned);
        self
    }
}

impl StoreUser {
    pub fn settings_doc(&self) -> Settings {
        self.settings.clone().map(|j| j.0).unwrap_or_default()
    }
    pub fn parent_doc(&self) -> Parent {
        self.parent.clone().map(|j| j.0).unwrap_or_default()
    }
    pub fn spouse_doc(&self) -> Spouse {
        self.spouse.clone().map(|j| j.0).unwrap_or_default()
    }
    pub fn configs_doc(&self) -> Configs {
        self.configs.clone().map(|j| j.0).unwrap_or_default()
    }
    pub fn preferences_doc(&self) -> Preferences {
        self.preferences.clone().map(|j| j.0).unwrap_or_default()
    }
    pub fn json_data_doc(&self) -> JsonData {
        self.json_data.clone().map(|j| j.0).unwrap_or_default()
    }
    pub fn json_data_empty_doc(&self) -> JsonDataEmpty {
        self.json_data_empty
            .clone()
            .map(|j| j.0)
            .unwrap_or_default()
    }

    /// `@john.settings`, to change in place: a NULL store starts empty.
    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings.get_or_insert_default().0
    }
    /// `@john.spouse`, to change in place.
    pub fn spouse_mut(&mut self) -> &mut Spouse {
        &mut self.spouse.get_or_insert_default().0
    }
    /// `@john.configs`, to change in place.
    pub fn configs_mut(&mut self) -> &mut Configs {
        &mut self.configs.get_or_insert_default().0
    }
    /// `@john.json_data`, to change in place.
    pub fn json_data_mut(&mut self) -> &mut JsonData {
        &mut self.json_data.get_or_insert_default().0
    }

    pub fn color(&self) -> Option<String> {
        self.settings_doc().color
    }
    pub fn homepage(&self) -> Option<String> {
        self.settings_doc().homepage
    }
    pub fn parent_name(&self) -> Option<String> {
        self.parent_doc().name
    }
    pub fn parent_birthday(&self) -> Option<String> {
        self.parent_doc().birthday
    }
    pub fn partner_name(&self) -> Option<String> {
        self.spouse_doc().name
    }
    pub fn partner_birthday(&self) -> Option<String> {
        self.spouse_doc().birthday
    }
    pub fn secret_question(&self) -> Option<String> {
        self.configs_doc().secret_question
    }
    pub fn two_factor_auth_configs(&self) -> Option<bool> {
        self.configs_doc().two_factor_auth
    }
    pub fn login_retry_config(&self) -> Option<i64> {
        self.configs_doc().login_retry
    }
    pub fn remember_login(&self) -> Option<bool> {
        self.preferences_doc().remember_login
    }
    pub fn height(&self) -> Option<String> {
        self.json_data_doc().height
    }
    pub fn weight(&self) -> Option<String> {
        self.json_data_doc().weight
    }
    pub fn is_a_good_guy(&self) -> Option<bool> {
        self.json_data_empty_doc().is_a_good_guy
    }
}

/// The `@john` of `StoreTest#setup`.
pub async fn john(tx: &impl Primary) -> StoreUser {
    StoreUser::new()
        .set(StoreUser::name, "John Doe")
        .set(
            StoreUser::settings,
            Json(Settings::default().with_color("black")),
        )
        .set(
            StoreUser::parent,
            Json(Parent {
                name: Some("Quinn".into()),
                birthday: None,
            }),
        )
        .set(
            StoreUser::spouse,
            Json(Spouse {
                name: Some("Dallas".into()),
                birthday: Some("1997-11-1".into()),
            }),
        )
        .set(
            StoreUser::preferences,
            Json(Preferences {
                remember_login: Some(true),
            }),
        )
        .set(
            StoreUser::json_data,
            Json(JsonData {
                height: Some("tall".into()),
                ..JsonData::default()
            }),
        )
        .set(
            StoreUser::json_data_empty,
            Json(JsonDataEmpty {
                is_a_good_guy: Some(true),
            }),
        )
        .create()
        .on(tx)
        .await
        .expect("john")
}

/// `store :settings` whose `color` holds a nested hash (`"color" => { "jenny" => "blue" }`,
/// `store_test.rb:236`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NestedSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<BTreeMap<String, String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
}

/// `Admin::User` over `admin_users`, with the nested `settings` document. The fixtures hold it as YAML.
#[model(table_name = "admin_users")]
pub struct NestedStoreUser {
    pub id: Id<NestedStoreUser>,
    pub name: Option<String>,
    pub settings: Option<Coded<Yaml<NestedSettings>>>,
}

impl NestedStoreUser {
    /// `store_accessor :settings, :homepage`
    pub const HOMEPAGE: Key<Self, NestedSettings, Option<String>, Writes> =
        Key::coded(Self::settings, |s: &NestedSettings| s.homepage.clone())
            .writes(|s, v| s.homepage = v);

    pub fn settings_doc(&self) -> NestedSettings {
        self.settings.clone().map(|c| c.0).unwrap_or_default()
    }
    pub fn color(&self) -> Option<BTreeMap<String, String>> {
        self.settings_doc().color
    }
    pub fn homepage(&self) -> Option<String> {
        self.settings_doc().homepage
    }
}

/// `Admin::User.find_by_name("Jamis")`.
pub async fn jamis(tx: &impl Primary) -> NestedStoreUser {
    NestedStoreUser::find_by(NestedStoreUser::name.eq("Jamis"))
        .on(tx)
        .await
        .expect("a query")
        .expect("jamis")
}

/// `Class.new(ActiveRecord::Base) { store_accessor :data, :color }`: one model, one list of keys.
#[model(table_name = "admin_users")]
pub struct StoreFirst {
    pub id: Id<StoreFirst>,
    #[column(stored(color))]
    pub data: Option<Json<Settings>>,
}

/// `Class.new(ActiveRecord::Base) { store_accessor :data, :width, :height }`.
#[model(table_name = "admin_users")]
pub struct StoreSecond {
    pub id: Id<StoreSecond>,
    #[column(stored(width, height))]
    pub data: Option<Json<Settings>>,
}

/// `Class.new(first_model) { store_accessor :data, :width, :height }`: the parent's keys, then its own.
#[model(table_name = "admin_users")]
pub struct StoreSub2 {
    pub id: Id<StoreSub2>,
    #[column(stored(..StoreFirst, width, height))]
    pub data: Option<Json<Settings>>,
}

/// `Class.new(first_model) { store_accessor :data, :area, :volume }`.
#[model(table_name = "admin_users")]
pub struct StoreSub3 {
    pub id: Id<StoreSub3>,
    #[column(stored(..StoreFirst, area, volume))]
    pub data: Option<Json<Settings>>,
}
