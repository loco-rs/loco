//! serializex2 steps V01..V07 (D2118).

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

steps! { "V01" => v01, "V02" => v02, "V03" => v03, "V04" => v04, "V05" => v05, "V06" => v06, "V07" => v07, "V08" => v08 }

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

/// V01 a nested JSON document: written compact, in key order, read back as the same value.
async fn v01(db: &Db) -> Value {
    let doc: Map = serde_json::from_value(
        json!({"theme": "dark", "n": 1, "ratio": 1.5, "on": true, "off": null, "list": [1, "two", [3]], "nested": {"a": {"b": []}}}),
    )
    .unwrap();
    let p = Profile::new()
        .set(Profile::name, "v01")
        .set(Profile::prefs, AsText(Serialized(doc)))
        .create(db)
        .await
        .unwrap();
    let again = named(db, "v01").await;
    json!({"loaded": again.prefs.map(|p| p.0 .0), "stored": raw(db, p.id).await.prefs})
}

/// V02 a YAML document with an array and a nested hash; a NULL column reads `{}`.
async fn v02(db: &Db) -> Value {
    let doc: Map =
        serde_json::from_value(json!({"a": 1, "b": ["x", "z"], "c": {"d": "e"}})).unwrap();
    let p = Profile::new()
        .set(Profile::name, "v02")
        .set(Profile::notes, Coded(doc))
        .create(db)
        .await
        .unwrap();
    let again = named(db, "v02").await;
    let blank = named(db, "blank").await;
    let stored: Option<Map> = raw(db, p.id)
        .await
        .notes
        .map(|t| serde_yaml::from_str(&t).unwrap());
    json!({"loaded": again.notes.map(|n| n.0), "blank": blank.notes.map(|n| n.0), "stored_parsed": stored})
}

/// V03 a stored document of the wrong type: Rails raises `SerializationTypeMismatch` on the read.
async fn v03(db: &Db) -> Value {
    let p = Profile::new()
        .set(Profile::name, "v03")
        .create(db)
        .await
        .unwrap();
    raw::execute(&format!(
        "UPDATE profiles SET prefs = '[1,2]' WHERE id = {}",
        p.id.get()
    ))
    .run(db)
    .await
    .unwrap();
    let read = Profile::find(p.id, db).await;
    json!({"mismatch": read.is_err()})
}

/// V04 the default of a serialized column is a new value each time: no state is shared.
async fn v04(db: &Db) -> Value {
    let a = Profile::new()
        .set(Profile::name, "v04a")
        .create(db)
        .await
        .unwrap();
    let b = Profile::new()
        .set(Profile::name, "v04b")
        .create(db)
        .await
        .unwrap();
    let mut first = Profile::find(a.id, db).await.unwrap();
    let second = Profile::find(b.id, db).await.unwrap();
    let mut tags = first.tags.take().map(|t| t.0 .0).unwrap_or_default();
    tags.push("x".to_owned());
    json!({"first": tags, "second": second.tags.map(|t| t.0 .0).unwrap_or_default(),
           "again": Profile::find(b.id, db).await.unwrap().tags.map(|t| t.0 .0).unwrap_or_default()})
}

/// V05 changes inside a serialized value: any other document is a change; putting it back is none.
async fn v05(db: &Db) -> Value {
    let p = named(db, "seeded").await;
    let original = p.prefs.clone().unwrap().0 .0;
    let mut edited = original.clone();
    edited.insert("n".to_owned(), json!(2));
    let mutated = p
        .clone()
        .change()
        .set(Profile::prefs, AsText(Serialized(edited.clone())));
    let reverted = p
        .clone()
        .change()
        .set(Profile::prefs, AsText(Serialized(edited)))
        .set(Profile::prefs, AsText(Serialized(original)));
    let mut nested = p.prefs.clone().unwrap().0 .0;
    nested.insert("deep".to_owned(), json!({"a": [1]}));
    let nested = p.change().set(Profile::prefs, AsText(Serialized(nested)));
    json!({"mutated": mutated.has_changes_to_save(), "reverted": reverted.has_changes_to_save(), "nested": nested.has_changes_to_save(),
           "was": mutated.attribute_was(Profile::prefs).map(|p| p.0 .0)})
}

/// V06 a plain model over the same table reads the stored text.
async fn v06(db: &Db) -> Value {
    let seeded = named(db, "seeded").await;
    let r = raw(db, seeded.id).await;
    let blank = named(db, "blank").await;
    let rb = raw(db, blank.id).await;
    json!({"prefs": r.prefs, "tags": r.tags, "notes": r.notes, "csv": r.csv, "settings": r.settings,
           "blank": [rb.prefs, rb.tags, rb.notes, rb.csv, rb.settings]})
}

/// V07 `update_all` of a serialized column and a plucked column both go through the coder.
async fn v07(db: &Db) -> Value {
    let doc: Map = serde_json::from_value(json!({"bulk": true, "n": [1, 2]})).unwrap();
    let n = Profile::filter(Profile::name.eq("blank"))
        .change()
        .set(Profile::prefs, AsText(Serialized(doc)))
        .update_all(db)
        .await
        .unwrap();
    let blank = named(db, "blank").await;
    let plucked: Vec<Option<Map>> = Profile::filter(Profile::name.eq("blank"))
        .select(Profile::prefs)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.map(|p| p.0 .0))
        .collect();
    json!({"updated": n, "prefs": blank.prefs.map(|p| p.0 .0), "plucked": plucked,
           "stored": raw(db, blank.id).await.prefs})
}

/// V08 a custom coder: an empty list is stored as the empty string, not NULL; both read back `[]`.
async fn v08(db: &Db) -> Value {
    let empty = Profile::new()
        .set(Profile::name, "v08e")
        .set(Profile::csv, Coded(Vec::new()))
        .create(db)
        .await
        .unwrap();
    let many = Profile::new()
        .set(Profile::name, "v08m")
        .set(Profile::csv, Coded(vec!["a".to_owned(), "b c".to_owned()]))
        .create(db)
        .await
        .unwrap();
    json!({"empty_loaded": named(db, "v08e").await.csv.map(|c| c.0), "empty_stored": raw(db, empty.id).await.csv,
           "many_loaded": named(db, "v08m").await.csv.map(|c| c.0), "many_stored": raw(db, many.id).await.csv,
           "blank": named(db, "blank").await.csv.map(|c| c.0)})
}
