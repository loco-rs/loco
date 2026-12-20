//! `serialize` and `store` (D1924): a NULL `serialize :prefs, type: Hash` column is `{}` for `attribute_was` too
//! (`ActiveModel::Type::Serialized#deserialize` of nil is `coder.load(nil)`), and `Key::text_json` is
//! `store :settings, coder: JSON` over a `text` column with per-key dirty tracking
//! (`color_changed?`, `color_was`, `saved_change_to_color`). SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::collections::BTreeMap;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{AsText, Key, Serialized};
use serde::{Deserialize, Serialize};

static SERIAL: scratch::Serial = scratch::Serial::new("xc_serialize_store_SERIAL");

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub color: Option<String>,
}

#[model(table_name = "xc_ss_profiles")]
pub struct Profile {
    pub id: Id<Profile>,
    pub prefs: Option<AsText<Serialized<BTreeMap<String, String>>>>,
    pub settings: Option<AsText<Json<Settings>>>,
}

const COLOR: Key<Profile, Settings, Option<String>> =
    Key::text_json(Profile::settings, |s| s.color.clone());

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let p = Profile::new().create().on(db).await.unwrap();
    // a NULL serialized Hash: was is {}, as Rails reads it
    let change = p.clone().change().set(
        Profile::prefs,
        AsText(Serialized(BTreeMap::from([(
            "a".to_owned(),
            "1".to_owned(),
        )]))),
    );
    assert!(change.has_changes_to_save());
    assert_eq!(
        change.attribute_was(Profile::prefs).map(|p| p.0 .0),
        Some(BTreeMap::new())
    );
    // per-key dirty tracking on a text store
    let first = p
        .change()
        .set(
            Profile::settings,
            AsText(Json(Settings {
                color: Some("red".to_owned()),
            })),
        )
        .update_saved()
        .on(db)
        .await
        .unwrap();
    assert!(first.saved_change_to_key(COLOR));
    let again = (*first).clone();
    let c = again.change().set(
        Profile::settings,
        AsText(Json(Settings {
            color: Some("blue".to_owned()),
        })),
    );
    assert!(c.will_save_change_to_key(COLOR));
    assert_eq!(c.attribute_was_key(COLOR), Some(Some("red".to_owned())));
    let saved = c.update_saved().on(db).await.unwrap();
    assert_eq!(
        saved.saved_key_change(COLOR),
        Some((Some("red".to_owned()), Some("blue".to_owned())))
    );
    assert_eq!(
        saved.key_before_last_save(COLOR),
        Some(Some("red".to_owned()))
    );
}

#[tokio::test]
async fn sqlite_serialize_store() {
    let _g = SERIAL.lock().await;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &["CREATE TABLE xc_ss_profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, prefs TEXT, settings TEXT)"],
    )
    .await;
}

#[tokio::test]
async fn postgres_serialize_store() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _g = SERIAL.lock().await;
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xc_ss_profiles",
            "CREATE TABLE xc_ss_profiles (id bigserial PRIMARY KEY, prefs text, settings text)",
        ],
    )
    .await;
    raw::execute("DROP TABLE xc_ss_profiles")
        .run()
        .on(&db)
        .await
        .unwrap();
}
