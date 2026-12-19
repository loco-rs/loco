//! Workload steps for the `jsonx2` app: `as_json` options beyond the `json` app: key order, column
//! types, nested include options, `has_one`, root with an include, the edges of `only` / `except`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use loco_orm::{to_json_list, Serializable, Spec};
use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};

use crate::schema::*;

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("X01", |db| Box::pin(x01(db))),
    ("X02", |db| Box::pin(x02(db))),
    ("X03", |db| Box::pin(x03(db))),
    ("X04", |db| Box::pin(x04(db))),
    ("X05", |db| Box::pin(x05(db))),
    ("X06", |db| Box::pin(x06(db))),
    ("X07", |db| Box::pin(x07(db))),
];

/// The top-level keys of a JSON object, in the order the text has them.
struct Keys(Vec<String>);

impl<'de> Deserialize<'de> for Keys {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Keys;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Keys, A::Error> {
                let mut keys = Vec::new();
                while let Some(k) = map.next_key::<String>()? {
                    map.next_value::<IgnoredAny>()?;
                    keys.push(k);
                }
                Ok(Keys(keys))
            }
        }
        d.deserialize_map(V)
    }
}

/// `{keys, value}`: the key order of the text and the value it parses to.
fn shown(text: loco_orm::Result<String>) -> Value {
    match text {
        Ok(t) => {
            let keys: Keys = serde_json::from_str(&t).unwrap_or(Keys(Vec::new()));
            json!({"keys": keys.0, "value": serde_json::from_str::<Value>(&t).unwrap()})
        }
        Err(e) => json!({"error": e.label()}),
    }
}

fn val(text: loco_orm::Result<String>) -> Value {
    match text {
        Ok(t) => serde_json::from_str(&t).unwrap(),
        Err(e) => json!({"error": e.label()}),
    }
}

/// X01 key order: Rails lists the table's columns (`attribute_names`), whatever order the class was written in.
async fn x01(db: &Db) -> Value {
    let line = Line::find(Id::new(1), db).await.unwrap();
    let bare = Line::find(Id::new(2), db).await.unwrap();
    json!({
        "all": shown(Serializable::new(&line).to_json()),
        "null_note": shown(Serializable::new(&bare).to_json()),
        "only": shown(Serializable::new(&line).only(Line::note).only(Line::id).to_json()),
        "except": shown(Serializable::new(&line).except(Line::qty).to_json()),
        "attribute_names": Line::COLUMNS.iter().map(|c| c.name).collect::<Vec<_>>(),
    })
}

/// X02 every column type, with its NULL.
async fn x02(db: &Db) -> Value {
    let rows = Sample::query().order(Sample::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|r| shown(Serializable::new(r).to_json()))
        .collect::<Vec<_>>())
}

/// X03 the edges of `only` / `except`.
async fn x03(db: &Db) -> Value {
    let s = Sample::find(Id::new(1), db).await.unwrap();
    json!({
        "reordered": shown(Serializable::new(&s).only(Sample::flag).only(Sample::id).only(Sample::label).to_json()),
        "except_key": shown(Serializable::new(&s).except(Sample::id).except(Sample::big).except(Sample::ratio).to_json()),
        "only_twice": shown(Serializable::new(&s).only(Sample::label).only(Sample::label).to_json()),
        "except_all_but_one": shown(Serializable::new(&s)
            .except(Sample::id).except(Sample::big).except(Sample::ratio).except(Sample::amount)
            .except(Sample::born_on).except(Sample::seen_at).except(Sample::flag).to_json()),
    })
}

/// X04 a nested include with its own options at every level.
async fn x04(db: &Db) -> Value {
    let writer = Writer::query()
        .includes(Writer::entries.includes(Entry::remarks.includes(Remark::writer)))
        .find(Id::new(1), db)
        .await
        .unwrap();
    let spec = Serializable::<_, Writer>::of(&writer)
        .only(Writer::id)
        .only(Writer::name)
        .include(
            Writer::entries,
            Spec::new()
                .except(Entry::writer_id)
                .except(Entry::body)
                .include(
                    Entry::remarks,
                    Spec::new()
                        .only(Remark::id)
                        .only(Remark::rating)
                        .include(Remark::writer, Spec::new().only(Writer::name)),
                ),
        );
    shown(spec.to_json())
}

/// X05 `has_one`: present (an object) and absent (`null`).
async fn x05(db: &Db) -> Value {
    let one = Writer::query()
        .includes(Writer::bio)
        .find(Id::new(1), db)
        .await
        .unwrap();
    let two = Writer::query()
        .includes(Writer::bio)
        .find(Id::new(2), db)
        .await
        .unwrap();
    let go = |w| {
        val(Serializable::<_, Writer>::of(w)
            .only(Writer::id)
            .include(Writer::bio, Spec::new().except(Bio::writer_id))
            .to_json())
    };
    json!({"with": go(&one), "without": go(&two)})
}

/// X06 `root`: the object under its class name; an include inside it has no root of its own.
async fn x06(db: &Db) -> Value {
    let writer = Writer::query()
        .includes(Writer::entries)
        .find(Id::new(1), db)
        .await
        .unwrap();
    let plain = Writer::find(Id::new(2), db).await.unwrap();
    let both = [plain.clone()];
    json!({
        "record": val(Serializable::<_, Writer>::of(&plain).only(Writer::name).root("writer").to_json()),
        "with_include": val(Serializable::<_, Writer>::of(&writer)
            .only(Writer::name)
            .include(Writer::entries, Spec::new().only(Entry::title))
            .root("writer")
            .to_json()),
        "list": val(to_json_list(&both, &Spec::<Writer>::new().only(Writer::name), Some("writer"))),
        "empty_list": val(to_json_list::<Writer, Writer>(&[], &Spec::<Writer>::new(), Some("writer"))),
    })
}

/// X07 `methods` with `only`: the computed key stays; order is columns, methods, then includes.
async fn x07(db: &Db) -> Value {
    let writer = Writer::query()
        .includes(Writer::entries)
        .find(Id::new(1), db)
        .await
        .unwrap();
    let s = Serializable::<_, Writer>::of(&writer)
        .only(Writer::name)
        .include(
            Writer::entries,
            Spec::new()
                .only(Entry::id)
                .method("title_len", |e: &Entry| e.title.len()),
        );
    shown(s.to_json())
}
