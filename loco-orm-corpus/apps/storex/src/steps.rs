//! Workload steps Z01..Z06 (D2113): keys written through a store, the same on a json column, per-key dirty
//! tracking, a store with arbitrary keys, replacing and clearing a store.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::{AsText, Key, Serialized};
use serde_json::{json, Value};

use crate::schema::{Account, Map, Options, Settings};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "Z01" => z01, "Z02" => z02, "Z03" => z03, "Z04" => z04, "Z05" => z05, "Z06" => z06 }

const COLOR: Key<Account, Settings, Option<String>> =
    Key::text_serialized(Account::settings, |s| s.color.clone());
const SIZE: Key<Account, Settings, Option<String>> =
    Key::text_serialized(Account::settings, |s| s.size.clone());

fn na(why: &str) -> Value {
    json!({"n_a": why})
}

async fn named(db: &Db, name: &str) -> Account {
    Account::filter(Account::name.eq(name))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

pub static PG: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The stored text of `settings`, `options` and `extras`.
async fn raw_of(db: &Db, id: i64) -> (Option<String>, Option<String>, Option<String>) {
    loco_orm::raw::query::<(Option<String>, Option<String>, Option<String>)>(&format!(
        "select settings, cast(options as text), extras from accounts where id = {id}"
    ))
    .one(db)
    .await
    .unwrap()
}

fn parsed(t: &Option<String>) -> Value {
    t.as_ref()
        .map_or(Value::Null, |t| serde_json::from_str(t).unwrap())
}

/// A store reads as the empty hash when its column is NULL.
fn store_doc(t: &Option<String>) -> Value {
    match parsed(t) {
        Value::Null => json!({}),
        other => other,
    }
}

fn settings_of(a: &Account) -> Settings {
    a.settings.clone().map(|s| s.0 .0).unwrap_or_default()
}

fn options_of(a: &Account) -> Options {
    a.options.clone().map(|o| o.0).unwrap_or_default()
}

/// Z01 a key written through the store: the others survive, the stored document is the store.
async fn z01(db: &Db) -> Value {
    let a = named(db, "seeded").await;
    let mut s = settings_of(&a);
    s.color = Some("blue".to_owned());
    a.change()
        .set(Account::settings, AsText(Serialized(s)))
        .update(db)
        .await
        .unwrap();
    let again = named(db, "seeded").await;
    let raw = parsed(&raw_of(db, *a.id.get()).await.0);
    let b = named(db, "blank").await;
    let mut s = settings_of(&b);
    s.size = Some("S".to_owned());
    b.change()
        .set(Account::settings, AsText(Serialized(s)))
        .update(db)
        .await
        .unwrap();
    let blank = named(db, "blank").await;
    json!({"color": settings_of(&again).color, "size": settings_of(&again).size, "raw": raw,
           "from_blank": [settings_of(&blank).size, settings_of(&blank).color, parsed(&raw_of(db, *b.id.get()).await.0)]})
}

/// Z02 the same on a json column.
async fn z02(db: &Db) -> Value {
    let a = named(db, "seeded").await;
    let mut o = options_of(&a);
    o.language = Some("en".to_owned());
    a.change()
        .set(Account::options, Json(o))
        .update(db)
        .await
        .unwrap();
    let again = named(db, "seeded").await;
    let raw = parsed(&raw_of(db, *a.id.get()).await.1);
    let mut o = options_of(&again);
    o.sound = Some(false);
    again
        .change()
        .set(Account::options, Json(o))
        .update(db)
        .await
        .unwrap();
    let last = named(db, "seeded").await;
    json!({"language": options_of(&again).language, "sound": options_of(&again).sound, "raw": raw,
           "sound_false": [options_of(&last).sound, parsed(&raw_of(db, *a.id.get()).await.1)]})
}

/// Z03 dirty tracking of keys: the same value is no change.
async fn z03(db: &Db) -> Value {
    let a = named(db, "seeded").await;
    let mut s = settings_of(&a);
    s.color = Some("blue".to_owned());
    let c = a.change().set(Account::settings, AsText(Serialized(s)));
    let changed = json!([
        c.will_save_change_to_key(COLOR),
        c.attribute_was_key(COLOR),
        c.attribute_change_key(COLOR).map(|(x, y)| json!([x, y])),
        c.will_save_change_to_key(SIZE),
        c.will_save_change_to(Account::settings)
    ]);
    let saved = c.update_saved(db).await.unwrap();
    let saved_json = json!([
        saved.saved_change_to_key(COLOR),
        saved.saved_key_change(COLOR),
        saved.key_before_last_save(COLOR),
        saved.saved_change_to_key(SIZE)
    ]);
    let same = named(db, "seeded").await;
    let same_c = same
        .change()
        .set(Account::settings, AsText(Serialized(settings_of(&same))));
    json!({"changed": changed, "saved": saved_json,
           "same_value": [same_c.will_save_change_to_key(COLOR), same_c.will_save_change_to(Account::settings), same_c.has_changes_to_save()]})
}

/// Z04 a store with arbitrary keys: read, write, delete a key.
async fn z04(db: &Db) -> Value {
    let a = named(db, "seeded").await;
    let mut extras = a.extras.clone().map(|e| e.0 .0).unwrap_or_default();
    extras.insert("c".to_owned(), json!(true));
    extras.shift_remove("a");
    a.change()
        .set(Account::extras, AsText(Serialized(extras)))
        .update(db)
        .await
        .unwrap();
    let again = named(db, "seeded").await;
    let b = named(db, "seeded").await;
    let mut e = b.extras.clone().unwrap().0 .0;
    e.insert("b".to_owned(), json!("y"));
    let c = b.change().set(Account::extras, AsText(Serialized(e)));
    json!({"extras": again.extras.map(|e| e.0 .0), "raw": parsed(&raw_of(db, *a.id.get()).await.2),
           "blank": named(db, "blank").await.extras.map(|e| e.0 .0).unwrap_or_default(),
           "dirty_in_place": [c.will_save_change_to(Account::extras), c.has_changes_to_save()]})
}

/// Z05 replacing a whole store, and clearing it.
async fn z05(db: &Db) -> Value {
    let a = named(db, "seeded").await;
    a.change()
        .set(
            Account::settings,
            AsText(Serialized(Settings {
                color: Some("green".to_owned()),
                size: None,
            })),
        )
        .update(db)
        .await
        .unwrap();
    let r = named(db, "seeded").await;
    let replaced = json!([
        settings_of(&r).color,
        settings_of(&r).size,
        parsed(&raw_of(db, *a.id.get()).await.0)
    ]);
    r.change()
        .set(Account::settings, AsText(Serialized(Settings::default())))
        .update(db)
        .await
        .unwrap();
    let c = named(db, "seeded").await;
    let cleared = json!([
        settings_of(&c).color,
        parsed(&raw_of(db, *a.id.get()).await.0)
    ]);
    let blank = named(db, "blank").await;
    json!({"replaced": replaced, "cleared": cleared,
           "blank_reads": [settings_of(&blank).color,
                           store_doc(&raw_of(db, *blank.id.get()).await.0), parsed(&raw_of(db, *blank.id.get()).await.1),
                           options_of(&blank).language]})
}

/// Z06 the keys of the stores, and reading a store by key name.
async fn z06(db: &Db) -> Value {
    let attrs: serde_json::Map<String, Value> = Account::stored_attributes()
        .into_iter()
        .map(|(column, keys)| (column.to_owned(), json!(keys)))
        .collect();
    let a = named(db, "seeded").await;
    let blank = named(db, "blank").await;
    json!({"stored_attributes": attrs,
           "indifferent": [a.settings.stored("color"), a.settings.stored("color"), a.settings.stored_keys()],
           "options": [a.options.stored("language"), a.options.stored("sound"), a.options.stored_keys()],
           "extras": [a.extras.stored("a"), a.extras.stored("b"), a.extras.stored("zz"), a.extras.stored_keys()],
           "blank": [blank.settings.stored("color"), blank.settings.stored_keys()]})
}

#[allow(dead_code)]
async fn unused(db: &Db) {
    let _ = (
        named(db, "x").await,
        raw_of(db, 1).await,
        parsed(&None),
        settings_of,
        options_of,
        SIZE,
        AsText(Serialized(Map::new())),
    );
}
