//! Migrations and models.

use loco_orm::coded::{Codec, Coded};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{AsText, Serialized};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub struct CreateProfiles;

impl Change for CreateProfiles {
    fn change(&self, s: &mut Schema) {
        s.create_table("profiles", |t| {
            t.id();
            t.string("name").limit(40);
            t.text("prefs").null();
            t.text("tags").null();
            t.text("notes").null();
            t.text("csv").null();
            t.text("settings").null();
            t.json("options").null();
            t.text("meta").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_profiles", CreateProfiles),
    )
    .up()
    .await
    .expect("migrate");
}

pub type Map = indexmap::IndexMap<String, Value>;

/// `serialize :notes, coder: YAML` (a hash).
pub struct Yaml;

impl Codec for Yaml {
    type Value = Map;
    fn dump(value: &Map) -> Option<String> {
        serde_yaml::to_string(value)
            .ok()
            .map(|y| format!("---\n{y}"))
    }
    fn load(text: Option<&str>) -> Result<Map, String> {
        match text {
            None => Ok(Map::new()),
            Some(t) => serde_yaml::from_str::<Option<Map>>(t)
                .map(Option::unwrap_or_default)
                .map_err(|e| e.to_string()),
        }
    }
}

/// `serialize :csv, coder: CsvCoder` with `dump(v) = v.join(",")`, `load(s) = s ? s.split(",") : []`.
pub struct Csv;

impl Codec for Csv {
    type Value = Vec<String>;
    fn dump(value: &Vec<String>) -> Option<String> {
        Some(value.join(","))
    }
    fn load(text: Option<&str>) -> Result<Vec<String>, String> {
        Ok(text
            .map(|t| {
                t.split(',')
                    .filter(|_| !t.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default())
    }
}

/// `store :settings, accessors: [:color, :homepage], coder: JSON`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
}

/// `store_accessor :options, :language, :sound` on a json column.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Options {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<bool>,
}

#[model(table_name = "profiles")]
pub struct Profile {
    pub id: Id<Profile>,
    pub name: String,
    pub prefs: Option<AsText<Serialized<Map>>>,
    pub tags: Option<AsText<Serialized<Vec<String>>>>,
    pub notes: Option<Coded<Yaml>>,
    pub csv: Option<Coded<Csv>>,
    pub settings: Option<AsText<Json<Settings>>>,
    pub options: Option<Json<Options>>,
    pub meta: Option<AsText<Json<Value>>>,
}

/// The same rows with every serialized column as the text it is stored as.
#[model(table_name = "profiles")]
pub struct Raw {
    pub id: Id<Raw>,
    pub name: String,
    pub prefs: Option<String>,
    pub tags: Option<String>,
    pub notes: Option<String>,
    pub csv: Option<String>,
    pub settings: Option<String>,
    pub options: Option<Json<serde_json::Value>>,
    pub meta: Option<String>,
}
