//! Cachekeyx steps CK01..CK07. Every step is portable. NOW is 2026-12-10T12:00:00Z (fixed clock). The collection keys carry the
//! md5 of the SQL, so a key that matches means the SQL text did.

use std::future::Future;
use std::pin::Pin;
use std::sync::OnceLock;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{DNote, Note, Shop, VNote};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("CK01", |db| Box::pin(ck01(db))),
    ("CK02", |db| Box::pin(ck02(db))),
    ("CK03", |db| Box::pin(ck03(db))),
    ("CK04", |db| Box::pin(ck04(db))),
    ("CK05", |db| Box::pin(ck05(db))),
    ("CK06", |db| Box::pin(ck06(db))),
    ("CK07", |db| Box::pin(ck07(db))),
];

pub fn install(_db: &Db) {}

fn at_s(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn nid(n: i64) -> Id<Note> {
    Id::<Note>::new(n)
}

/// A record's three keys.
fn keys<M: loco_orm::integration::CacheKey>(m: &M) -> Value {
    json!([m.cache_key(), m.cache_version(), m.cache_key_with_version()])
}

/// CK01: record keys.
async fn ck01(db: &Db) -> Value {
    let a = Note::find(nid(1)).await.unwrap();
    let e = Note::find(nid(5)).await.unwrap();
    let v = VNote::find(Id::<VNote>::new(1)).on(db).await.unwrap();
    let d = DNote::find(Id::<DNote>::new(1)).on(db).await.unwrap();
    json!({"alpha": keys(&a), "epsilon": keys(&e), "versioned": keys(&v), "named": keys(&d)})
}

/// CK02: `touch(time:)` and an update move the keys.
async fn ck02(db: &Db) -> Value {
    let when = at_s("2026-06-07T08:09:10.111213Z");
    let touched = Note::find(nid(2))
        .await
        .unwrap()
        .touch_at(when)
        .await
        .unwrap();
    let before = keys(&Note::find(nid(3)).await.unwrap());
    let updated = Note::find(nid(3))
        .await
        .unwrap()
        .change()
        .set(Note::title, "gamma2")
        .update()
        .await
        .unwrap();
    let vt = VNote::find(Id::<VNote>::new(4))
        .on(db)
        .await
        .unwrap()
        .touch_at(when)
        .await
        .unwrap();
    // A row whose `updated_at` is NULL: an update stamps it, and the key follows.
    let blank_before = keys(&Note::find(nid(5)).await.unwrap());
    let blank = Note::find(nid(5))
        .await
        .unwrap()
        .change()
        .set(Note::title, "epsilon2")
        .update()
        .await
        .unwrap();
    json!({"touched": keys(&touched), "before": before, "updated": keys(&updated), "versioned_touched": keys(&vt),
           "blank_before": blank_before, "blank_updated": keys(&blank)})
}

/// CK03: collection keys.
async fn ck03(db: &Db) -> Value {
    json!({
        "all": Note::query().cache_key().on(db).await.unwrap(),
        "where": Note::filter(Note::shop_id.eq(Id::<Shop>::new(1))).cache_key().on(db).await.unwrap(),
        "ordered": Note::query().order(Note::title).cache_key().on(db).await.unwrap(),
        "version": Note::query().cache_version().on(db).await.unwrap(),
        "with_version": Note::query().cache_key_with_version().on(db).await.unwrap(),
    })
}

/// CK04: limit / offset / distinct go through a derived table; joins and select change the SQL.
async fn ck04(db: &Db) -> Value {
    json!({
        "limit": Note::query().order(Note::id).limit(2).cache_key().on(db).await.unwrap(),
        "offset": Note::query().order(Note::id).limit(2).offset(1).cache_key().on(db).await.unwrap(),
        "distinct": Note::query().distinct().cache_key().on(db).await.unwrap(),
        "joins": Note::query().joins(Note::shop).cache_key().on(db).await.unwrap(),
        "select": Note::query().select(Note::id).cache_key().on(db).await.unwrap(),
    })
}

/// CK05: another timestamp column, and an empty collection.
async fn ck05(db: &Db) -> Value {
    json!({
        "edited": Note::query().cache_key_with(Note::edited_at).on(db).await.unwrap(),
        "created": Note::query().cache_key_with(Note::created_at).on(db).await.unwrap(),
        "empty": Note::filter(Note::title.eq("nothing")).cache_key().on(db).await.unwrap(),
        "empty_edited": Note::filter(Note::title.eq("nothing")).cache_key_with(Note::edited_at).on(db).await.unwrap(),
        "only_null_edited": Note::filter(Note::title.eq("epsilon")).cache_key_with(Note::edited_at).on(db).await.unwrap(),
    })
}

/// CK06: `collection_cache_versioning`: a stable key, the size and time in the version.
async fn ck06(db: &Db) -> Value {
    json!({
        "key": VNote::query().cache_key().on(db).await.unwrap(),
        "version": VNote::query().cache_version().on(db).await.unwrap(),
        "with_version": VNote::query().cache_key_with_version().on(db).await.unwrap(),
        "limited": VNote::query().order(VNote::id).limit(2).cache_version().on(db).await.unwrap(),
    })
}

/// CK07: the table.
async fn ck07(_db: &Db) -> Value {
    let rows = Note::query().order(Note::id).all().await.unwrap();
    json!(rows
        .iter()
        .map(|n| json!([
            n.id.into_inner(),
            n.title,
            n.updated_at
                .map(|u| u.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
        ]))
        .collect::<Vec<_>>())
}
