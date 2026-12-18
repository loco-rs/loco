//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::r#gen::{account_id, post_id};
use crate::schema::{Account, DatedAccount, Post};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("U01", |db| Box::pin(u01(db))),
    ("U02", |db| Box::pin(u02(db))),
    ("U03", |db| Box::pin(u03(db))),
    ("U04", |db| Box::pin(u04(db))),
    ("U05", |db| Box::pin(u05(db))),
    ("U06", |db| Box::pin(u06(db))),
    ("U07", |db| Box::pin(u07(db))),
];

fn pg() -> bool {
    PG.load(Ordering::Relaxed)
}

fn now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

fn uuid_of(s: &str) -> Uuid {
    Uuid::parse_str(s).unwrap()
}

fn label(e: Error) -> String {
    e.label().to_string()
}

/// U01 the database default: two accounts without an id get lowercase, version-4, distinct uuids.
/// Rails has no default on SQLite (a text key column accepts NULL), so it is PostgreSQL only.
async fn u01(db: &Db) -> Value {
    if !pg() {
        return json!({"skipped": "postgres-only"});
    }
    let a = Account::new()
        .set(Account::name, "gen-a")
        .set(Account::created_at, now())
        .set(Account::updated_at, now())
        .create(db)
        .await
        .unwrap();
    let b = Account::new()
        .set(Account::name, "gen-b")
        .set(Account::created_at, now())
        .set(Account::updated_at, now())
        .create(db)
        .await
        .unwrap();
    let shape = |u: &Uuid| {
        let s = u.to_string();
        s == s.to_lowercase() && s.len() == 36 && s.as_bytes()[14] == b'4'
    };
    let n = Account::query().count(db).await.unwrap();
    // The ids are random: remove the rows so the table dump stays comparable.
    Account::filter(Account::name.in_list(["gen-a", "gen-b"]))
        .delete_all(db)
        .await
        .unwrap();
    json!({"shape": [shape(&a.id), shape(&b.id)], "distinct": a.id != b.id, "accounts": n})
}

/// U02 `first` / `last` with a uuid key: key order, then `implicit_order_column = created_at`.
async fn u02(db: &Db) -> Value {
    let low = |id: Uuid| id.to_string();
    let first = Post::query().first(db).await.unwrap().map(|p| low(p.id));
    let last = Post::query().last(db).await.unwrap().map(|p| low(p.id));
    let d_first = DatedAccount::query()
        .first(db)
        .await
        .unwrap()
        .map(|a| a.name);
    let d_last = DatedAccount::query()
        .last(db)
        .await
        .unwrap()
        .map(|a| a.name);
    json!({"first": first, "last": last, "dated_first": d_first, "dated_last": d_last})
}

/// U03 uuid foreign keys: the owner of a post, a collection per account, an eager load.
async fn u03(db: &Db) -> Value {
    let post = Post::find(uuid_of(&post_id(3)), db).await.unwrap();
    let owner = post.related(Post::account).sole(db).await.unwrap();
    let ann = Account::find(uuid_of(&account_id(1)), db).await.unwrap();
    let mut titles: Vec<String> = ann
        .related(Account::posts)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    titles.sort();
    let loaded = Account::query()
        .filter(Account::id.in_list([uuid_of(&account_id(1)), uuid_of(&account_id(2))]))
        .order(Account::name)
        .includes(Account::posts)
        .all(db)
        .await
        .unwrap();
    let counts: Vec<Value> = loaded
        .iter()
        .map(|a| json!([a.name, a.posts().len()]))
        .collect();
    json!({"owner": owner.name, "ann": titles, "loaded": counts})
}

/// U04 a uuid that is not there: `find` is `not_found`, `find_by` is null. A string that is not a
/// uuid at all cannot reach the typed `find`; Rails casts it to nil and raises `RecordNotFound`.
async fn u04(db: &Db) -> Value {
    let missing = Account::find(uuid_of("00000000-0000-4000-8000-0000000fffff"), db)
        .await
        .map(|_| "ok".to_string())
        .unwrap_or_else(label);
    let by = Account::find_by(
        Account::id.eq(uuid_of("00000000-0000-4000-8000-0000000fffff")),
        db,
    )
    .await
    .unwrap()
    .map(|a| a.name);
    let malformed = match Uuid::parse_str("not-a-uuid") {
        Ok(u) => Account::find(u, db)
            .await
            .map(|_| "ok".to_string())
            .unwrap_or_else(label),
        Err(_) => "not_found".to_string(),
    };
    json!({"missing": missing, "find_by": by, "malformed": malformed})
}

/// U05 `insert_all` with uuid ids: a duplicate id is skipped (`ON CONFLICT DO NOTHING`).
async fn u05(db: &Db) -> Value {
    let ann = uuid_of(&account_id(1));
    let rows = vec![
        Post::new()
            .set(Post::id, uuid_of(&post_id(1)))
            .set(Post::account_id, ann)
            .set(Post::title, "dup")
            .set(Post::created_at, now())
            .set(Post::updated_at, now()),
        Post::new()
            .set(Post::id, uuid_of(&post_id(7)))
            .set(Post::account_id, ann)
            .set(Post::title, "eta")
            .set(Post::created_at, now())
            .set(Post::updated_at, now()),
        Post::new()
            .set(Post::id, uuid_of(&post_id(8)))
            .set(Post::account_id, ann)
            .set(Post::title, "theta")
            .set(Post::created_at, now())
            .set(Post::updated_at, now()),
    ];
    // Rails `insert_all` skips the duplicate; `insert_all!` raises (`insert_all` without the flag).
    let raising: Vec<_> = rows.iter().take(1).cloned().collect();
    let strict = Post::insert_all(raising)
        .run(db)
        .await
        .map(|n| n.to_string())
        .unwrap_or_else(label);
    let inserted = Post::insert_all(rows)
        .on_conflict_ignore()
        .run(db)
        .await
        .unwrap();
    let ids: Vec<String> = Post::query()
        .order(Post::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.id.to_string())
        .collect();
    json!({"inserted": inserted, "strict": strict, "ids": ids, "count": ids.len()})
}

/// U06 uuid in `IN`, ordering and grouping.
async fn u06(db: &Db) -> Value {
    let wanted = [post_id(8), post_id(2), post_id(5)].map(|s| uuid_of(&s));
    let titles: Vec<String> = Post::filter(Post::id.in_list(wanted))
        .order(Post::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    let mut per: Vec<(String, i64)> = Post::query()
        .group(Post::account_id)
        .select((Post::account_id, loco_orm::sql::count()))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(a, n): (Uuid, i64)| (a.to_string(), n))
        .collect();
    per.sort();
    json!({"titles": titles, "per_account": per})
}

/// U07 update and delete by uuid key, a duplicate key and an orphan key.
async fn u07(db: &Db) -> Value {
    let dee = uuid_of(&account_id(4));
    let renamed = Account::find(dee, db)
        .await
        .unwrap()
        .change()
        .set(Account::name, "dee2")
        .update(db)
        .await
        .unwrap();
    let dup = Account::new()
        .set(Account::id, dee)
        .set(Account::name, "clash")
        .set(Account::created_at, now())
        .set(Account::updated_at, now())
        .create(db)
        .await
        .map(|_| "ok".to_string())
        .unwrap_or_else(label);
    let orphan = Post::new()
        .set(Post::id, uuid_of(&post_id(9)))
        .set(
            Post::account_id,
            uuid_of("00000000-0000-4000-8000-00000000ffff"),
        )
        .set(Post::title, "orphan")
        .set(Post::created_at, now())
        .set(Post::updated_at, now())
        .create(db)
        .await
        .map(|_| "ok".to_string())
        .unwrap_or_else(label);
    Account::find(dee, db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let gone = Account::find_by(Account::id.eq(dee), db)
        .await
        .unwrap()
        .is_none();
    json!({"renamed": renamed.name, "dup": dup, "orphan": orphan, "gone": gone,
           "accounts": Account::query().count(db).await.unwrap()})
}
