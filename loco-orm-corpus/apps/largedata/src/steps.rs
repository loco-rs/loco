//! Workload steps for the `largedata` app: big text and blobs, NUL bytes, unicode in where, LIKE,
//! length and order. Digests as CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use loco_orm::LikePattern;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::schema::Doc;

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("D01", |db| Box::pin(d01(db))),
    ("D02", |db| Box::pin(d02(db))),
    ("D03", |db| Box::pin(d03(db))),
    ("D04", |db| Box::pin(d04(db))),
    ("D05", |db| Box::pin(d05(db))),
    ("D06", |db| Box::pin(d06(db))),
    ("D07", |db| Box::pin(d07(db))),
    ("D08", |db| Box::pin(d08(db))),
];

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn text_digest(s: &str) -> Value {
    json!({"chars": s.chars().count(), "sha256": hex(&Sha256::digest(s.as_bytes()))})
}

fn blob_digest(b: &[u8]) -> Value {
    json!({"bytes": b.len(), "sha256": hex(&Sha256::digest(b))})
}

/// A deterministic text of `n` characters mixing 1-, 2-, 3- and 4-byte characters.
fn text_of(n: usize) -> String {
    "aé日😀".chars().cycle().take(n).collect()
}

/// A deterministic blob of `n` bytes, NULs included.
fn blob_of(n: usize) -> Vec<u8> {
    (0..n).map(|i| ((i * 7 + i / 251) % 256) as u8).collect()
}

fn ids(rows: &[Doc]) -> Vec<i64> {
    rows.iter().map(|d| d.id.into_inner()).collect()
}

async fn put(db: &Db, title: &str, body: String, data: Option<Vec<u8>>) -> Doc {
    Doc::new()
        .set(Doc::title, title)
        .set(Doc::body, body)
        .set(Doc::data, data)
        .create(db)
        .await
        .unwrap()
}

/// D01 text of 0, 1, 255, 65535, 65536 and 1,000,000 characters read back unchanged.
async fn d01(db: &Db) -> Value {
    let mut out = Vec::new();
    for n in [0usize, 1, 255, 65_535, 65_536, 1_000_000] {
        let text = text_of(n);
        let doc = put(db, &format!("text {n}"), text.clone(), None).await;
        let back = Doc::find(doc.id, db).await.unwrap();
        out.push(json!({"n": n, "same": back.body == text, "digest": text_digest(&back.body)}));
    }
    json!(out)
}

/// D02 binary round trips: every byte value, runs of NULs, an empty blob, a large one.
async fn d02(db: &Db) -> Value {
    let all: Vec<u8> = (0..=255u8).collect();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("all bytes", all),
        ("nuls", vec![0; 16]),
        ("nul inside", b"ab\0cd\0\0ef".to_vec()),
        ("empty", Vec::new()),
        ("large", blob_of(1_000_000)),
    ];
    let mut out = Vec::new();
    for (name, bytes) in cases {
        let doc = put(db, name, String::new(), Some(bytes.clone())).await;
        let back = Doc::find(doc.id, db).await.unwrap();
        let same = back.data.as_deref() == Some(&bytes[..]);
        let found = Doc::filter(Doc::data.eq(bytes.clone()))
            .count(db)
            .await
            .unwrap();
        out.push(json!({"case": name, "same": same, "digest": blob_digest(back.data.as_deref().unwrap_or(&[])), "found": found}));
    }
    let null = put(db, "null", String::new(), None).await;
    json!({"cases": out, "null_is_none": Doc::find(null.id, db).await.unwrap().data.is_none()})
}

/// D03 a very long string in `where`: equality, LIKE with the needle last, and a miss.
async fn d03(db: &Db) -> Value {
    let long = text_of(200_000);
    let mut doc_text = long.clone();
    doc_text.push_str("NEEDLE-xyz");
    let doc = put(db, "long", doc_text.clone(), None).await;
    let eq = Doc::filter(Doc::body.eq(doc_text.clone()))
        .count(db)
        .await
        .unwrap();
    let eq_miss = Doc::filter(Doc::body.eq(long.clone()))
        .count(db)
        .await
        .unwrap();
    let contains =
        Doc::filter(Doc::body.like(LikePattern::new("%NEEDLE-xyz".to_string()).escape('\\')))
            .count(db)
            .await
            .unwrap();
    let starts =
        Doc::filter(Doc::body.like(LikePattern::new(format!("{}%", &long[..40])).escape('\\')))
            .count(db)
            .await
            .unwrap();
    let len = Doc::filter(Doc::id.eq(doc.id))
        .select(loco_orm::sql::length(Doc::body))
        .first(db)
        .await
        .unwrap();
    json!({"eq": eq, "eq_miss": eq_miss, "like_end": contains, "like_start": starts, "length": len})
}

/// D04 unicode in `where`, LIKE and `length`: emoji, combining marks, CJK, a zero-width space.
async fn d04(db: &Db) -> Value {
    let mut out = Vec::new();
    for needle in [
        "😀", "e\u{301}", "é", "日本", "ÄÖÜ", "ß", "\u{200b}", "🇵🇹", "zèbre",
    ] {
        let eq = Doc::filter(Doc::title.eq(needle)).all(db).await.unwrap();
        let like =
            Doc::filter(Doc::title.like(LikePattern::new(format!("%{needle}%")).escape('\\')))
                .order(Doc::id)
                .all(db)
                .await
                .unwrap();
        out.push(json!({"needle": needle, "eq": ids(&eq), "like": ids(&like)}));
    }
    let lengths = Doc::query()
        .filter(Doc::id.le(Id::new(14)))
        .order(Doc::id)
        .select((Doc::id, loco_orm::sql::length(Doc::title)))
        .all(db)
        .await
        .unwrap();
    json!({"needles": out, "lengths": lengths.iter().map(|(i, n)| json!([i.into_inner(), n])).collect::<Vec<_>>()})
}

/// D05 ordering of mixed-script titles: the adapter's default collation and a lowercased key.
async fn d05(db: &Db) -> Value {
    let default = Doc::query()
        .filter(Doc::id.le(Id::new(14)))
        .order(Doc::title)
        .order(Doc::id)
        .all(db)
        .await
        .unwrap();
    let lower = Doc::query()
        .filter(Doc::id.le(Id::new(14)))
        .order(loco_orm::sql::lower(Doc::title))
        .order(Doc::id)
        .all(db)
        .await
        .unwrap();
    json!({"default": ids(&default), "lower": ids(&lower)})
}

/// D06 `like` on a pattern that differs from the stored text only in ASCII case: Rails'
/// `matches(pattern, nil, true)` (case-sensitive: `GLOB` on SQLite, `LIKE` on PostgreSQL), D49.
async fn d06(db: &Db) -> Value {
    let mut out = Vec::new();
    for needle in ["alpha", "ALPHA", "%lPh%", "STRASSE", "straSSe"] {
        let hits =
            Doc::filter(Doc::title.like(LikePattern::new(format!("%{needle}%")).escape('\\')))
                .order(Doc::id)
                .all(db)
                .await
                .unwrap();
        out.push(json!({"needle": needle, "like": ids(&hits)}));
    }
    json!(out)
}

/// D07 the case-insensitive match (Rails `matches`: `ILIKE` on PostgreSQL, `LIKE` on SQLite).
async fn d07(db: &Db) -> Value {
    let mut out = Vec::new();
    for needle in [
        "alpha", "ALPHA", "lPh", "STRASSE", "straSSe", "é", "É", "ä", "Ä",
    ] {
        let hits =
            Doc::filter(Doc::title.ilike(LikePattern::new(format!("%{needle}%")).escape('\\')))
                .order(Doc::id)
                .all(db)
                .await
                .unwrap();
        out.push(json!({"needle": needle, "ilike": ids(&hits)}));
    }
    json!(out)
}

/// D08 the hand-written `LIKE` string through raw SQL: adapter-defined (ASCII-case-insensitive on SQLite).
async fn d08(db: &Db) -> Value {
    let mut out = Vec::new();
    for needle in ["alpha", "ALPHA", "%lPh%", "STRASSE", "straSSe", "é", "É"] {
        let marker = if db.dialect() == loco_orm::Dialect::Postgres {
            "$1"
        } else {
            "?"
        };
        let rows = loco_orm::raw::query::<(i64,)>(&format!(
            "SELECT id FROM docs WHERE title LIKE {marker} ORDER BY id"
        ))
        .bind(format!("%{needle}%"))
        .all(db)
        .await
        .unwrap();
        out.push(json!({"needle": needle, "like": rows.iter().map(|r| r.0).collect::<Vec<_>>()}));
    }
    json!(out)
}
