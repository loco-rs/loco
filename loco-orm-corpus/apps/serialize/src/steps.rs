//! Workload steps. Each returns a JSON value (the SPEC defines it).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::coded::Coded;
use loco_orm::prelude::*;
use loco_orm::{AsText, Key, Serialized};
use serde_json::{json, Value};

use crate::schema::{Csv, Map, Options, Profile, Raw, Settings, Yaml};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "S01" => s01, "S02" => s02, "S03" => s03, "S04" => s04, "S05" => s05, "S06" => s06,
    "S07" => s07, "S08" => s08, "S09" => s09, "S10" => s10, "S11" => s11, "S12" => s12,
}

/// `store_accessor :settings, :color, :homepage`: one `Key` each, declared once.
const COLOR: Key<Profile, Settings, Option<String>> =
    Key::text_json(Profile::settings, |s| s.color.clone());

async fn named(db: &Db, name: &str) -> Profile {
    Profile::filter(Profile::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

async fn raw(db: &Db, id: Id<Profile>) -> Raw {
    Raw::query()
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.id.get() == id.get())
        .unwrap()
}

fn parsed(text: &Option<String>) -> Value {
    text.as_deref()
        .map_or(Value::Null, |t| serde_json::from_str(t).unwrap())
}

/// S01 `serialize :prefs, type: Hash, coder: JSON`: written as a JSON document, read back as the hash.
async fn s01(db: &Db) -> Value {
    let p = Profile::new()
        .set(Profile::name, "s01")
        .set(
            Profile::prefs,
            AsText(Serialized(Map::from([
                ("theme".to_owned(), json!("dark")),
                ("n".to_owned(), json!(1)),
            ]))),
        )
        .create(db)
        .await
        .unwrap();
    let again = named(db, "s01").await;
    json!({"prefs": again.prefs.map(|p| p.0 .0), "raw": parsed(&raw(db, p.id).await.prefs)})
}

/// S02 a NULL column reads as the class' empty value; assigning the empty value writes NULL.
async fn s02(db: &Db) -> Value {
    let blank = named(db, "blank").await;
    let seeded = named(db, "seeded").await;
    let cleared = seeded
        .change()
        .set(Profile::prefs, AsText(Serialized(Map::new())))
        .update(db)
        .await
        .unwrap();
    json!({"blank_prefs": blank.prefs.map(|p| p.0 .0), "blank_tags": blank.tags.map(|t| t.0 .0),
           "cleared_raw": raw(db, cleared.id).await.prefs})
}

/// S03 `serialize :notes, coder: YAML`: the loaded hash (the YAML text differs by emitter).
async fn s03(db: &Db) -> Value {
    let seeded = named(db, "seeded").await;
    let p = Profile::new()
        .set(Profile::name, "s03")
        .set(
            Profile::notes,
            Coded::<Yaml>(Map::from([
                ("a".to_owned(), json!(1)),
                ("b".to_owned(), json!(["x", "z"])),
            ])),
        )
        .create(db)
        .await
        .unwrap();
    let again = named(db, "s03").await;
    json!({"seeded": seeded.notes.map(|n| n.0), "created": again.notes.map(|n| n.0),
           "stored": raw(db, p.id).await.notes.is_some()})
}

/// S04 a custom coder (`dump`/`load`): the stored text is its own, NULL goes through `load(nil)`.
async fn s04(db: &Db) -> Value {
    let p = Profile::new()
        .set(Profile::name, "s04")
        .set(
            Profile::csv,
            Coded::<Csv>(vec!["p".to_owned(), "q".to_owned()]),
        )
        .create(db)
        .await
        .unwrap();
    let blank = named(db, "blank").await;
    json!({"raw": raw(db, p.id).await.csv, "blank": blank.csv.map(|c| c.0),
           "seeded": named(db, "seeded").await.csv.map(|c| c.0)})
}

/// S05 nil: an attribute left unset is NULL in the table and reads as the coder's default.
async fn s05(db: &Db) -> Value {
    let p = Profile::new()
        .set(Profile::name, "s05")
        .create(db)
        .await
        .unwrap();
    let r = raw(db, p.id).await;
    let again = named(db, "s05").await;
    json!({"raw_nulls": [r.prefs.is_none(), r.tags.is_none(), r.notes.is_none(), r.csv.is_none(), r.settings.is_none(), r.options.is_none(), r.meta.is_none()],
           "prefs": again.prefs.map(|p| p.0 .0), "notes": again.notes.map(|n| n.0), "csv": again.csv.map(|c| c.0)})
}

/// S06 dirty tracking of a serialized column: the same value is no change, another is.
async fn s06(db: &Db) -> Value {
    let p = named(db, "seeded").await;
    let same = p.clone().change().set(
        Profile::prefs,
        AsText(Serialized(p.prefs.clone().unwrap().0 .0)),
    );
    let other = p.change().set(
        Profile::prefs,
        AsText(Serialized(Map::from([(
            "theme".to_owned(),
            json!("light"),
        )]))),
    );
    json!({"same": same.has_changes_to_save(), "other": other.has_changes_to_save(),
           "other_was": other.attribute_was(Profile::prefs).map(|p| p.0 .0)})
}

/// S07 `store :settings, accessors: [:color, :homepage], coder: JSON` on a text column.
async fn s07(db: &Db) -> Value {
    let p = Profile::new()
        .set(Profile::name, "s07")
        .set(
            Profile::settings,
            AsText(Json(Settings {
                color: Some("green".to_owned()),
                homepage: None,
            })),
        )
        .create(db)
        .await
        .unwrap();
    let again = named(db, "s07").await;
    let s = again.settings.unwrap().0 .0;
    json!({"color": s.color, "homepage": s.homepage, "raw": parsed(&raw(db, p.id).await.settings)})
}

/// S08 a store that is NULL answers every accessor with nil.
async fn s08(db: &Db) -> Value {
    let blank = named(db, "blank").await;
    let s = blank.settings.map(|s| s.0 .0).unwrap_or_default();
    let o = blank.options.map(|o| o.0).unwrap_or_default();
    json!({"color": s.color, "homepage": s.homepage, "language": o.language, "sound": o.sound})
}

/// S09 per-key dirty tracking on the text store: `color_changed?`, `color_was`, `color_change`, then the saved forms.
async fn s09(db: &Db) -> Value {
    let p = named(db, "seeded").await;
    let mut s = p.settings.clone().unwrap().0 .0;
    s.color = Some("blue".to_owned());
    let c = p.change().set(Profile::settings, AsText(Json(s)));
    let before = json!({"changed": c.will_save_change_to_key(COLOR), "was": c.attribute_was_key(COLOR),
                        "change": c.attribute_change_key(COLOR).map(|(a, b)| json!([a, b]))});
    let saved = c.update_saved(db).await.unwrap();
    json!({"before": before, "saved_change": saved.saved_key_change(COLOR), "saved": saved.saved_change_to_key(COLOR),
           "before_last_save": saved.key_before_last_save(COLOR)})
}

/// S10 `store_accessor :options, :language, prefix: true` / `:sound, suffix: :pref` on a json column: the same keys.
async fn s10(db: &Db) -> Value {
    let p = named(db, "seeded").await;
    let o = p.options.clone().unwrap().0;
    json!({"options_language": o.language, "sound_pref": o.sound})
}

/// S11 per-key dirty tracking on the json column.
async fn s11(db: &Db) -> Value {
    let lang: Key<Profile, Options, Option<String>> =
        Key::new(Profile::options, |o| o.language.clone());
    let sound: Key<Profile, Options, Option<bool>> = Key::new(Profile::options, |o| o.sound);
    let p = named(db, "seeded").await;
    let mut o = p.options.clone().unwrap().0;
    o.language = Some("en".to_owned());
    let c = p.change().set(Profile::options, Json(o));
    json!({"language_changed": c.will_save_change_to_key(lang), "sound_changed": c.will_save_change_to_key(sound),
           "language_was": c.attribute_was_key(lang)})
}

/// S12 `attribute :meta, :json` on a text column: a JSON value, NULL, and the stored text.
async fn s12(db: &Db) -> Value {
    let p = Profile::new()
        .set(Profile::name, "s12")
        .set(Profile::meta, AsText(Json(json!({"n": 2, "l": [1, 2]}))))
        .create(db)
        .await
        .unwrap();
    let again = named(db, "s12").await;
    let blank = named(db, "blank").await;
    json!({"meta": again.meta.map(|m| m.0 .0), "blank": blank.meta.map(|m| m.0 .0),
           "raw": parsed(&raw(db, p.id).await.meta)})
}
