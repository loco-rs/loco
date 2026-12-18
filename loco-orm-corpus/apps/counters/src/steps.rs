//! Workload steps. Every step prints the counters of every topic and photo after it.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Comment, Note, Photo, Reply, Topic};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin(wrap($f(db), db)))),+];
    };
}

steps! {
    "K01" => k01, "K02" => k02, "K03" => k03, "K04" => k04, "K05" => k05, "K06" => k06,
    "K07" => k07, "K08" => k08, "K09" => k09, "K10" => k10, "K11" => k11, "K12" => k12,
    "K13" => k13, "K14" => k14, "K15" => k15, "K16" => k16, "K17" => k17, "K18" => k18,
}

fn seed_stamp() -> Timestamp {
    chrono::NaiveDateTime::parse_from_str("2026-02-01 00:00:00", "%Y-%m-%d %H:%M:%S")
        .unwrap()
        .and_utc()
}

/// The step's value plus every counter afterwards: `[topic id, replies, notes, comments, touched]`
/// per topic, `[photo id, comments]` per photo.
async fn wrap(step: impl Future<Output = Value>, db: &Db) -> Value {
    let value = step.await;
    let topics = Topic::query().order(Topic::id).all(db).await.unwrap();
    let photos = Photo::query().order(Photo::id).all(db).await.unwrap();
    json!({"result": value,
           "topics": topics.iter().map(|t| json!([*t.id.get(), t.replies_count, t.notes_total, t.comments_count,
                                                  t.updated_at != seed_stamp()])).collect::<Vec<_>>(),
           "photos": photos.iter().map(|p| json!([*p.id.get(), p.comments_count])).collect::<Vec<_>>()})
}

fn t(n: i64) -> Id<Topic> {
    Id::new(n)
}

async fn reply(db: &Db, topic: i64, body: &str) -> Reply {
    Reply::new()
        .set(Reply::topic_id, t(topic))
        .set(Reply::body, body)
        .create(db)
        .await
        .unwrap()
}

/// K01 three replies: the topic counts them; `touch` is not on, so `updated_at` stays.
async fn k01(db: &Db) -> Value {
    for b in ["r1", "r2", "r3"] {
        reply(db, 1, b).await;
    }
    json!(null)
}

/// K02 `destroy` of a reply moves the counter down.
async fn k02(db: &Db) -> Value {
    let r = Reply::filter(Reply::body.eq("r3"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    r.destroy(db).await.unwrap();
    json!(null)
}

/// K03 a reply moved to another topic: the old owner counts one less, the new one one more.
async fn k03(db: &Db) -> Value {
    let r = Reply::filter(Reply::body.eq("r2"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    r.change()
        .set(Reply::topic_id, t(2))
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// K04 `delete_all` (no callbacks) leaves the counters as they are.
async fn k04(db: &Db) -> Value {
    reply(db, 2, "r4").await;
    let n = Reply::filter(Reply::body.eq("r4"))
        .delete_all(db)
        .await
        .unwrap();
    json!({"deleted": n})
}

/// K05 `topic.replies.destroy_all`: every reply is destroyed and counted down.
async fn k05(db: &Db) -> Value {
    reply(db, 2, "r5").await;
    let topic = Topic::find(t(2), db).await.unwrap();
    let gone = topic.assoc(Topic::replies).destroy_all(db).await.unwrap();
    json!({"destroyed": gone.len()})
}

/// K06 `topic.replies.delete(reply)`: dependent destroy, counted down.
async fn k06(db: &Db) -> Value {
    let a = reply(db, 1, "r6").await;
    let b = reply(db, 1, "r7").await;
    let topic = Topic::find(t(1), db).await.unwrap();
    let n = topic
        .assoc(Topic::replies)
        .delete_many(&[a, b], db)
        .await
        .unwrap();
    json!({"deleted": n})
}

/// K07 notes: a custom counter column (`notes_total`) and `touch: true` on the owner.
async fn k07(db: &Db) -> Value {
    Note::new()
        .set(Note::topic_id, t(1))
        .set(Note::body, "n1")
        .create(db)
        .await
        .unwrap();
    Note::new()
        .set(Note::topic_id, t(1))
        .set(Note::body, "n2")
        .create(db)
        .await
        .unwrap();
    json!(null)
}

/// K08 a note destroyed: counted down, the owner touched.
async fn k08(db: &Db) -> Value {
    let n = Note::filter(Note::body.eq("n2"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    n.destroy(db).await.unwrap();
    json!(null)
}

/// K09 polymorphic comments on a topic and on a photo.
async fn k09(db: &Db) -> Value {
    Comment::new()
        .set_morph(Comment::commentable, t(1))
        .set(Comment::body, "c1")
        .create(db)
        .await
        .unwrap();
    Comment::new()
        .set_morph(Comment::commentable, t(1))
        .set(Comment::body, "c2")
        .create(db)
        .await
        .unwrap();
    Comment::new()
        .set_morph(Comment::commentable, Id::<Photo>::new(1))
        .set(Comment::body, "c3")
        .create(db)
        .await
        .unwrap();
    json!(null)
}

/// K10 a comment moved from a topic to a photo: the topic counts one less, the photo one more.
async fn k10(db: &Db) -> Value {
    let c = Comment::filter(Comment::body.eq("c2"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    c.change()
        .set_morph(Comment::commentable, Id::<Photo>::new(1))
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// K11 a polymorphic comment destroyed.
async fn k11(db: &Db) -> Value {
    let c = Comment::filter(Comment::body.eq("c3"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    c.destroy(db).await.unwrap();
    json!(null)
}

/// K12 `reset_counters`: a counter knocked out of step is set back to the live row count, for a plain
/// and for a polymorphic association.
async fn k12(db: &Db) -> Value {
    Topic::counters([t(1)])
        .add(Topic::replies_count, 40)
        .add(Topic::comments_count, 50)
        .update(db)
        .await
        .unwrap();
    Topic::counters([t(1)])
        .reset(Topic::replies)
        .update(db)
        .await
        .unwrap();
    Topic::counters([t(1)])
        .reset(Topic::comments)
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// K13 `update_counters` on two columns at once, and with `touch: true`.
async fn k13(db: &Db) -> Value {
    let a = Topic::counters([t(2)])
        .add(Topic::replies_count, 3)
        .add(Topic::notes_total, 2)
        .update(db)
        .await
        .unwrap();
    let b = Topic::counters([t(2)])
        .add(Topic::replies_count, -1)
        .touch()
        .update(db)
        .await
        .unwrap();
    json!({"first": a, "touched": b})
}

/// K14 `increment_counter` / `decrement_counter` on rows that exist and on one that does not.
async fn k14(db: &Db) -> Value {
    let up = Topic::counters([t(1)])
        .add(Topic::comments_count, 1)
        .update(db)
        .await
        .unwrap();
    let down = Topic::counters([t(1)])
        .add(Topic::comments_count, -1)
        .update(db)
        .await
        .unwrap();
    let missing = Topic::counters([t(99)])
        .add(Topic::comments_count, 1)
        .update(db)
        .await
        .unwrap();
    json!({"up": up, "down": down, "missing": missing})
}

/// K15 a counter taken below zero is stored as given.
async fn k15(db: &Db) -> Value {
    Topic::counters([t(2)])
        .add(Topic::notes_total, -10)
        .update(db)
        .await
        .unwrap();
    json!(null)
}

/// K16 a reply for a topic that does not exist: the foreign key refuses, no counter moves.
async fn k16(db: &Db) -> Value {
    let r = Reply::new()
        .set(Reply::topic_id, t(999))
        .set(Reply::body, "orphan")
        .create(db)
        .await;
    json!({"error": r.err().map(|e| e.label().to_string())})
}

/// K17 a rolled back transaction takes its counter moves with it.
async fn k17(db: &Db) -> Value {
    let r: Result<()> = db
        .transaction(async |tx| {
            Reply::new()
                .set(Reply::topic_id, t(1))
                .set(Reply::body, "rolled")
                .create(tx)
                .await?;
            Err(Error::Configuration("rollback".into()))
        })
        .await;
    json!({"failed": r.is_err()})
}

/// K18 reset every counter of both topics from the live rows.
async fn k18(db: &Db) -> Value {
    Topic::counters([t(1), t(2)])
        .reset((Topic::replies, Topic::notes, Topic::comments))
        .update(db)
        .await
        .unwrap();
    json!(null)
}
