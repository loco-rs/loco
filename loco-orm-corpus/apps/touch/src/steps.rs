//! Touch steps TC01..TC12. Every step is portable. NOW is 2026-12-10T12:00:00Z; a step that moves the clock
//! runs on a second connection whose fixed clock is NOW plus an offset. The SQL column lists come from the
//! statement hook (only INSERT/UPDATE), so the stamped columns and the number of UPDATEs are compared.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Mutex, OnceLock};

use chrono::Duration;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Comment, Editor, Post, Stamp, VEditor};

pub static URL: OnceLock<String> = OnceLock::new();

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("TC01", |db| Box::pin(tc01(db))),
    ("TC02", |db| Box::pin(tc02(db))),
    ("TC03", |db| Box::pin(tc03(db))),
    ("TC04", |db| Box::pin(tc04(db))),
    ("TC05", |db| Box::pin(tc05(db))),
    ("TC06", |db| Box::pin(tc06(db))),
    ("TC07", |db| Box::pin(tc07(db))),
    ("TC08", |db| Box::pin(tc08(db))),
    ("TC09", |db| Box::pin(tc09(db))),
    ("TC10", |db| Box::pin(tc10(db))),
    ("TC11", |db| Box::pin(tc11(db))),
    ("TC12", |db| Box::pin(tc12(db))),
];

static SQL: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Record every INSERT and UPDATE the pools run (the hook is on the base connection and on each `at`).
fn hook(db: &Db) {
    db.on_statement(|e| {
        let sql = e.sql();
        if sql.starts_with("UPDATE ") || sql.starts_with("INSERT ") {
            SQL.lock().unwrap().push(sql.to_owned());
        }
    });
}

pub fn install(db: &Db) {
    hook(db);
}

/// `{table, insert|update: [columns]}` for one statement.
fn columns(sql: &str) -> Value {
    if let Some(rest) = sql.strip_prefix("INSERT INTO ") {
        let table = rest
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches('"')
            .to_owned();
        let open = rest.find('(').unwrap_or(0) + 1;
        let close = rest.find(") VALUES").unwrap_or(rest.len());
        let names: Vec<String> = rest[open..close]
            .split(',')
            .map(|c| c.trim().trim_matches('"').to_owned())
            .collect();
        return json!({"table": table, "insert": names});
    }
    let table = sql
        .strip_prefix("UPDATE ")
        .and_then(|r| r.split_whitespace().next())
        .unwrap_or("")
        .trim_matches('"')
        .to_owned();
    let mut names = Vec::new();
    let mut from = 0;
    while let Some(at) = ["SET \"", ", \""]
        .iter()
        .filter_map(|p| sql[from..].find(p).map(|i| (i, p.len())))
        .min()
    {
        let start = from + at.0 + at.1;
        let Some(end) = sql[start..].find('"') else {
            break;
        };
        let name = &sql[start..start + end];
        if sql[start + end..].starts_with("\" = ") {
            names.push(name.to_owned());
        }
        from = start + end;
    }
    json!({"table": table, "update": names})
}

fn take() -> Value {
    let all: Vec<String> = std::mem::take(&mut *SQL.lock().unwrap());
    json!(all.iter().map(|s| columns(s)).collect::<Vec<_>>())
}

pub fn base() -> Timestamp {
    "2026-12-10T12:00:00Z".parse().unwrap()
}

fn ts(t: &Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn ots(t: &Option<Timestamp>) -> Value {
    t.as_ref().map_or(Value::Null, |t| json!(ts(t)))
}

fn at_s(s: &str) -> Timestamp {
    s.parse().unwrap()
}

/// A connection to the same database whose clock reads NOW plus `mins` minutes.
async fn at(mins: i64) -> Db {
    let db = Db::connect_with(
        loco_orm::ConnectOptions::new(URL.get().unwrap().clone())
            .max_connections(2)
            .clock(loco_orm::FixedClock(base() + Duration::minutes(mins))),
    )
    .await
    .unwrap();
    hook(&db);
    db
}

async fn post(db: &Db, id: i64) -> Post {
    Post::find(Id::<Post>::new(id)).on(db).await.unwrap()
}

async fn state(_db: &Db) -> Value {
    let authors: Vec<Value> = Author::query()
        .order(Author::id)
        .all()
        .await
        .unwrap()
        .iter()
        .map(|a| json!([a.id.into_inner(), ts(&a.created_at), ts(&a.updated_at)]))
        .collect();
    let editors: Vec<Value> = Editor::query()
        .order(Editor::id)
        .all()
        .await
        .unwrap()
        .iter()
        .map(|e| json!([e.id.into_inner(), ots(&e.edited_at), ts(&e.updated_at)]))
        .collect();
    let posts: Vec<Value> = Post::query()
        .order(Post::id)
        .all()
        .await
        .unwrap()
        .iter()
        .map(|p| {
            json!([
                p.id.into_inner(),
                p.title,
                ots(&p.seen_at),
                ts(&p.created_at),
                ts(&p.updated_at)
            ])
        })
        .collect();
    let comments: Vec<Value> = Comment::query()
        .order(Comment::id)
        .all()
        .await
        .unwrap()
        .iter()
        .map(|c| json!([c.id.into_inner(), c.body, ts(&c.updated_at)]))
        .collect();
    json!({"authors": authors, "editors": editors, "posts": posts, "comments": comments})
}

/// TC01: a comment is created at +10 min: the post and, through it, the author and the editor are touched.
async fn tc01(db: &Db) -> Value {
    let later = at(10).await;
    let c = Comment::new()
        .set(Comment::post_id, Id::<Post>::new(1))
        .set(Comment::body, "yo")
        .create()
        .on(&later)
        .await
        .unwrap();
    json!({"created": [c.id.into_inner(), ts(&c.created_at), ts(&c.updated_at)], "sql": take(), "state": state(db).await})
}

/// TC02: a post update at +20 touches its author and its editor (`edited_at` and `updated_at`).
async fn tc02(db: &Db) -> Value {
    let later = at(20).await;
    let p = post(db, 2)
        .await
        .change()
        .set(Post::title, "second!")
        .update()
        .on(&later)
        .await
        .unwrap();
    json!({"post": [p.title, ts(&p.updated_at)], "sql": take(), "state": state(db).await})
}

/// TC03: a no-op save moves nothing; destroying a comment touches the post and the author.
async fn tc03(db: &Db) -> Value {
    let later = at(30).await;
    let p = post(db, 2).await;
    let same = p
        .change()
        .set(Post::title, "second!")
        .update()
        .on(&later)
        .await
        .unwrap();
    let noop = json!({"updated_at": ts(&same.updated_at), "sql": take(), "state": state(db).await});
    let later = at(40).await;
    let c = Comment::find(Id::<Comment>::new(2)).on(db).await.unwrap();
    c.destroy().on(&later).await.unwrap();
    json!({"noop": noop, "destroy": {"sql": take(), "state": state(db).await}})
}

/// TC04: `touch(time:)` and touch with extra columns (touching the post also touches its parents).
async fn tc04(db: &Db) -> Value {
    let later = at(50).await;
    let when = at_s("2026-12-11T08:30:00.250000Z");
    let p = post(db, 1).await.touch_at(when).on(&later).await.unwrap();
    let timed = json!({"updated_at": ts(&p.updated_at), "sql": take()});
    let p = post(db, 1)
        .await
        .touch_columns(Post::seen_at)
        .on(&later)
        .await
        .unwrap();
    let extra = json!({"updated_at": ts(&p.updated_at), "seen_at": ots(&p.seen_at), "sql": take()});
    let c = Comment::find(Id::<Comment>::new(1))
        .on(db)
        .await
        .unwrap()
        .touch_at(when)
        .on(&later)
        .await
        .unwrap();
    json!({"time": timed, "extra": extra, "comment": {"updated_at": ts(&c.updated_at), "sql": take()}, "state": state(db).await})
}

/// TC05: `touch_later` inside a transaction is one UPDATE at commit, whatever the number of asks.
async fn tc05(db: &Db) -> Value {
    let later = at(60).await;
    let p = post(db, 2).await;
    let mut inside = Value::Null;
    later
        .transaction(async |tx| {
            p.touch_later().await?;
            p.touch_columns_later(Post::seen_at).await?;
            p.touch_later().await?;
            inside = json!({"sql": take(), "post": ots(&Some(Post::find(Id::<Post>::new(2)).on(tx).await?.updated_at))});
            Ok::<_, loco_orm::Error>(())
        })
        .await
        .unwrap();
    json!({"inside": inside, "commit": take(), "state": state(db).await})
}

/// TC06: `touch_later` dropped by a rollback.
async fn tc06(db: &Db) -> Value {
    let later = at(70).await;
    let p = post(db, 1).await;
    let tx = later.begin().await.unwrap();
    p.touch_later().on(&tx).await.unwrap();
    let queued = take();
    tx.rollback().await.unwrap();
    json!({"queued": queued, "after": take(), "state": state(db).await})
}

/// TC07: `no_touching` on a model, then globally.
async fn tc07(db: &Db) -> Value {
    let later = at(80).await;
    let guarded = later.no_touching::<Post>();
    let c = Comment::new()
        .set(Comment::post_id, Id::<Post>::new(1))
        .set(Comment::body, "quiet")
        .create()
        .on(&guarded)
        .await
        .unwrap();
    let on_model = json!({"id": c.id.into_inner(), "sql": take(), "state": state(db).await});
    let all = later.no_touching_all();
    let c = Comment::new()
        .set(Comment::post_id, Id::<Post>::new(2))
        .set(Comment::body, "silent")
        .create()
        .on(&all)
        .await
        .unwrap();
    let global = json!({"id": c.id.into_inner(), "sql": take(), "no_touching": all.no_touching_for::<Post>(), "state": state(db).await});
    json!({"model": on_model, "global": global, "outside": later.no_touching_for::<Post>()})
}

/// TC08: `insert_all` and `upsert_all` stamp the managed timestamps (from the database clock in Rails, so the
/// stamps are checked for presence and then fixed to one value on both sides); `record_timestamps:` overrides.
async fn tc08(_db: &Db) -> Value {
    let later = at(90).await;
    let n = Author::insert_all([
        Author::new().set(Author::name, "cy"),
        Author::new().set(Author::name, "di"),
    ])
    .run()
    .on(&later)
    .await
    .unwrap();
    let ins = json!({"n": n, "sql": take()});
    let old = at_s("2026-12-02T00:00:00Z");
    let n = Stamp::insert_all([Stamp::new()
        .set(Stamp::label, "a")
        .set(Stamp::created_at, old)
        .set(Stamp::updated_at, old)])
    .run()
    .on(&later)
    .await
    .unwrap();
    let plain = json!({"n": n, "sql": take()});
    let n = Stamp::insert_all([Stamp::new().set(Stamp::label, "b")])
        .record_timestamps(true)
        .run()
        .on(&later)
        .await
        .unwrap();
    let forced = json!({"n": n, "sql": take()});
    let up = at(100).await;
    Author::upsert_all([
        Author::new()
            .set(Author::id, Id::<Author>::new(1))
            .set(Author::name, "ann"),
        Author::new()
            .set(Author::id, Id::<Author>::new(2))
            .set(Author::name, "bobby"),
    ])
    .on_conflict(Author::id)
    .update_all_columns()
    .run()
    .on(&up)
    .await
    .unwrap();
    let upsert = json!({"sql": take()});
    let authors = Author::query().order(Author::id).all().await.unwrap();
    let stamps = Stamp::query().order(Stamp::id).all().await.unwrap();
    let seen = json!({
        "authors": authors.iter().map(|a| json!([a.id.into_inner(), a.name, a.created_at != at_s("2026-12-01T09:00:00Z"), a.updated_at != at_s("2026-12-01T09:00:00Z")])).collect::<Vec<_>>(),
        "stamps": stamps.iter().map(|s| json!([s.id.into_inner(), s.label, s.created_at != old, s.updated_at != old])).collect::<Vec<_>>()});
    // Fix the database-clock stamps to one reading so the table dump compares.
    let fixed = at_s("2026-12-10T13:30:00Z");
    Author::filter(Author::id.in_list(vec![Id::<Author>::new(3), Id::<Author>::new(4)]))
        .change()
        .set(Author::created_at, fixed)
        .set(Author::updated_at, fixed)
        .update_all()
        .await
        .unwrap();
    Author::filter(Author::id.eq(Id::<Author>::new(2)))
        .change()
        .set(Author::updated_at, fixed)
        .update_all()
        .await
        .unwrap();
    Stamp::filter(Stamp::id.eq(Id::<Stamp>::new(2)))
        .change()
        .set(Stamp::created_at, fixed)
        .set(Stamp::updated_at, fixed)
        .update_all()
        .await
        .unwrap();
    let _ = take();
    json!({"insert": ins, "plain": plain, "forced": forced, "upsert": upsert, "seen": seen})
}

/// TC09: a model with `record_timestamps = false` writes neither column on create or update; `touch` still stamps.
async fn tc09(_db: &Db) -> Value {
    let later = at(110).await;
    let old = at_s("2026-12-02T00:00:00Z");
    let s = Stamp::new()
        .set(Stamp::label, "c")
        .set(Stamp::created_at, old)
        .set(Stamp::updated_at, old)
        .create()
        .on(&later)
        .await
        .unwrap();
    let created = json!({"sql": take(), "stamps": [ts(&s.created_at), ts(&s.updated_at)]});
    let s = s
        .change()
        .set(Stamp::label, "c2")
        .update()
        .on(&later)
        .await
        .unwrap();
    let updated = json!({"sql": take(), "stamps": [ts(&s.created_at), ts(&s.updated_at)]});
    let s = s.touch().on(&later).await.unwrap();
    json!({"create": created, "update": updated, "touch": {"sql": take(), "stamps": [ts(&s.created_at), ts(&s.updated_at)]}, "key": s.cache_key()})
}

/// TC10: `cache_key`, `cache_version`, `cache_key_with_version`.
async fn tc10(db: &Db) -> Value {
    let a = Author::find(Id::<Author>::new(1)).on(db).await.unwrap();
    let e = VEditor::find(Id::<VEditor>::new(1)).on(db).await.unwrap();
    let later = at(120).await;
    let moved = a
        .touch_at(at_s("2026-12-12T01:02:03.456789Z"))
        .on(&later)
        .await
        .unwrap();
    let e2 = e
        .touch_at(at_s("2026-12-12T01:02:03.456789Z"))
        .on(&later)
        .await
        .unwrap();
    json!({"plain": [a.cache_key(), a.cache_version(), a.cache_key_with_version()],
           "moved": [moved.cache_key(), moved.cache_version(), moved.cache_key_with_version()],
           "versioned": [e.cache_key(), e.cache_version(), e.cache_key_with_version()],
           "versioned_moved": [e2.cache_key(), e2.cache_version(), e2.cache_key_with_version()],
           "sql": take()})
}

/// TC11: `update_all` never stamps `updated_at`; `touch_all` does, without touching parents.
async fn tc11(db: &Db) -> Value {
    let later = at(130).await;
    let n = Post::filter(Post::id.eq(Id::<Post>::new(1)))
        .change()
        .set(Post::title, "first!")
        .update_all()
        .on(&later)
        .await
        .unwrap();
    let all = json!({"n": n, "sql": take()});
    let n = Post::filter(Post::id.eq(Id::<Post>::new(1)))
        .change()
        .set(Post::seen_at, at_s("2026-12-13T00:00:00Z"))
        .update_all()
        .on(&later)
        .await
        .unwrap();
    let col = json!({"n": n, "sql": take()});
    let n = Post::query()
        .all_rows()
        .change()
        .touch_all(None)
        .on(&later)
        .await
        .unwrap();
    let touch = json!({"n": n, "sql": take()});
    let n = Post::query()
        .all_rows()
        .change()
        .touch_all(Some(at_s("2026-12-14T00:00:00Z")))
        .on(&later)
        .await
        .unwrap();
    json!({"update_all": all, "update_all_col": col, "touch_all": touch, "touch_all_time": {"n": n, "sql": take()}, "state": state(db).await})
}

/// TC12: after all of it, the cascade from a deeper change: a post moves to another author.
async fn tc12(db: &Db) -> Value {
    let later = at(140).await;
    let p = post(db, 1)
        .await
        .change()
        .set(Post::author_id, Id::<Author>::new(2))
        .update()
        .on(&later)
        .await
        .unwrap();
    json!({"post": [p.author_id.into_inner(), ts(&p.updated_at)], "sql": take(), "state": state(db).await})
}
