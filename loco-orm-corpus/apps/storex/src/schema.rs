//! Migrations and models: `store` over a text column, `store_accessor` over a json column, a store with
//! arbitrary keys.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{AsText, Serialized};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub struct CreateAccounts;

impl Change for CreateAccounts {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(40);
            t.text("settings").null();
            t.json("options").null();
            t.text("extras").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_storex", CreateAccounts),
    )
    .up()
    .await
    .expect("migrate");
}

pub type Map = indexmap::IndexMap<String, Value>;

/// `store :settings, accessors: [:color, :size], coder: JSON`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

/// `store_accessor :options, :language, :sound` on a json column.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Options {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<bool>,
}

#[model]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
    #[column(stored(color, size))]
    pub settings: Option<AsText<Serialized<Settings>>>,
    #[column(stored(language, sound))]
    pub options: Option<Json<Options>>,
    pub extras: Option<AsText<Serialized<Map>>>,
}
