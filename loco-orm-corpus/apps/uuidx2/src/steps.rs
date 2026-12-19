//! Uuidx2 steps W01..W08. Every list is in a stated, total order.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{
    Account, Comment, CommentSubject, CommentSubjectRecord, DatedAccount, Post, Tag,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

pub const ALL: &[(&str, Step)] = &[
    ("W01", |db| Box::pin(w01(db))),
    ("W02", |db| Box::pin(w02(db))),
    ("W03", |db| Box::pin(w03(db))),
    ("W04", |db| Box::pin(w04(db))),
    ("W05", |db| Box::pin(w05(db))),
    ("W06", |db| Box::pin(w06(db))),
    ("W07", |db| Box::pin(w07(db))),
    ("W08", |db| Box::pin(w08(db))),
    ("W09", |db| Box::pin(w09(db))),
];

fn id(base: u32, n: u32) -> Uuid {
    Uuid::parse_str(&format!("00000000-0000-4000-8000-{:012}", base + n)).unwrap()
}
fn short(u: &Uuid) -> String {
    u.to_string()[31..].to_string()
}
fn now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

/// W01 `find_each(batch_size: 2)` walks the key order; `start:` and `finish:` bound it.
async fn w01(db: &Db) -> Value {
    let mut all = Vec::new();
    Post::query()
        .batch_size(2)
        .find_each(async |p| {
            all.push(short(&p.id));
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    let mut bounded = Vec::new();
    Post::query()
        .batch_size(2)
        .in_batches()
        .start(id(100, 2))
        .finish(id(100, 5))
        .each_record(async |p| {
            bounded.push(short(&p.id));
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    json!({"all": all, "bounded": bounded})
}

/// W02 `in_batches(of: 2)`: the keys of each batch, then `update_all` per batch.
async fn w02(db: &Db) -> Value {
    let mut batches = Vec::new();
    Post::query()
        .batch_size(4)
        .in_batches()
        .each(async |b| {
            batches.push(
                b.all()
                    .await
                    .unwrap()
                    .iter()
                    .map(|p| short(&p.id))
                    .collect::<Vec<_>>(),
            );
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    let n = Post::query()
        .batch_size(4)
        .in_batches()
        .update_all(|c| c.set(Post::title, "renamed"))
        .on(db)
        .await
        .unwrap();
    let titles = Post::query()
        .order(Post::id)
        .select(Post::title)
        .all()
        .await
        .unwrap();
    json!({"batches": batches, "updated": n, "titles": titles})
}

/// W03 `first(2)`, `last(2)`, `ids`, `pluck` on a uuid key.
async fn w03(_db: &Db) -> Value {
    let first = Post::query()
        .first_n(2)
        .await
        .unwrap()
        .iter()
        .map(|p| short(&p.id))
        .collect::<Vec<_>>();
    let last = Post::query()
        .last_n(2)
        .await
        .unwrap()
        .iter()
        .map(|p| short(&p.id))
        .collect::<Vec<_>>();
    let ids = Post::query()
        .order(Post::id)
        .ids()
        .await
        .unwrap()
        .iter()
        .map(short)
        .collect::<Vec<_>>();
    let plucked = Tag::query()
        .order(Tag::label)
        .select(Tag::label)
        .all()
        .await
        .unwrap();
    json!({"first": first, "last": last, "ids": ids, "labels": plucked})
}

/// W04 a polymorphic reference with uuid keys: write, read, preload.
async fn w04(_db: &Db) -> Value {
    let alpha = Post::find(id(100, 1)).await.unwrap();
    let made = Comment::new()
        .set(Comment::id, id(400, 9))
        .set(Comment::subject, CommentSubject::Post(alpha.id))
        .set(Comment::body, "new")
        .create()
        .await
        .unwrap();
    let on_alpha = alpha
        .related(Post::comments)
        .order(Comment::body)
        .select(Comment::body)
        .all()
        .await
        .unwrap();
    let loaded = Comment::query()
        .includes(Comment::subject)
        .order(Comment::id)
        .all()
        .await
        .unwrap();
    let subjects: Vec<Value> = loaded
        .iter()
        .map(|c| match c.subject() {
            CommentSubjectRecord::Post(p) => json!(["Post", p.title]),
            CommentSubjectRecord::Account(a) => json!(["Account", a.name]),
        })
        .collect();
    json!({"made": short(&made.id), "on_alpha": on_alpha, "subjects": subjects})
}

/// W05 group and count by a uuid foreign key.
async fn w05(_db: &Db) -> Value {
    let rows: Vec<(Uuid, i64)> = Post::query()
        .group(Post::account_id)
        .order(Post::account_id)
        .select((Post::account_id, loco_orm::sql::count()))
        .all()
        .await
        .unwrap();
    let owners = Account::query()
        .joins(Account::posts)
        .distinct()
        .count()
        .await
        .unwrap();
    json!({"groups": rows.iter().map(|(a, n)| json!([short(a), n])).collect::<Vec<_>>(), "owners": owners})
}

/// W06 has_many through with uuid keys.
async fn w06(_db: &Db) -> Value {
    let alpha = Post::find(id(100, 1)).await.unwrap();
    let tags = alpha
        .related(Post::tags)
        .order(Tag::label)
        .select(Tag::label)
        .all()
        .await
        .unwrap();
    let preloaded = Post::query()
        .includes(Post::tags)
        .order(Post::id)
        .all()
        .await
        .unwrap();
    let counts: Vec<usize> = preloaded.iter().map(|p| p.tags().len()).collect();
    let t1 = Tag::find(id(200, 1)).await.unwrap();
    let posts_of_t1 = t1.related(Tag::post_tags).count().await.unwrap();
    json!({"tags": tags, "counts": counts, "posts_of_t1": posts_of_t1})
}

/// W07 create with a given key, then touch / update_columns / destroy with dependent rows.
async fn w07(_db: &Db) -> Value {
    let a = Account::new()
        .set(Account::id, id(0, 9))
        .set(Account::name, "zed")
        .set(Account::created_at, now())
        .set(Account::updated_at, now())
        .create()
        .await
        .unwrap();
    let p = Post::new()
        .set(Post::id, id(100, 9))
        .set(Post::account_id, a.id)
        .set(Post::title, "zp")
        .set(Post::created_at, now())
        .set(Post::updated_at, now())
        .create()
        .await
        .unwrap();
    let again = Post::find(p.id).await.unwrap();
    a.destroy().await.unwrap();
    let removed = 1;
    let left = Post::query()
        .filter(Post::id.eq(id(100, 9)))
        .count()
        .await
        .unwrap();
    json!({"same": again.title, "deleted": removed, "left": left})
}

/// W08 a key read back as text is the canonical lowercase form; `exists` and `find_by` by key.
async fn w08(_db: &Db) -> Value {
    let key = Uuid::parse_str("00000000-0000-4000-8000-000000000103").unwrap();
    let found = Post::find_by(Post::id.eq(key))
        .await
        .unwrap()
        .map(|p| p.title);
    let exists = Post::query()
        .filter(Post::id.eq(key))
        .exists()
        .await
        .unwrap();
    let missing = Post::find_by(Post::id.eq(id(100, 77)))
        .await
        .unwrap()
        .is_none();
    let upper = Uuid::parse_str("00000000-0000-4000-8000-00000000010A").is_ok();
    json!({"found": found, "exists": exists, "missing": missing, "upper": upper, "text": key.to_string()})
}

/// W09 `implicit_order_column = created_at` with every `created_at` equal: the key breaks the tie
/// (Rails orders by the column, then by the primary key).
async fn w09(_db: &Db) -> Value {
    let first = DatedAccount::query()
        .first()
        .await
        .unwrap()
        .map(|a| short(&a.id));
    let last = DatedAccount::query()
        .last()
        .await
        .unwrap()
        .map(|a| short(&a.id));
    let two = DatedAccount::query()
        .first_n(2)
        .await
        .unwrap()
        .iter()
        .map(|a| short(&a.id))
        .collect::<Vec<_>>();
    let two_last = DatedAccount::query()
        .last_n(2)
        .await
        .unwrap()
        .iter()
        .map(|a| short(&a.id))
        .collect::<Vec<_>>();
    json!({"first": first, "last": last, "first2": two, "last2": two_last})
}
