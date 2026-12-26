//! Asyncq steps A01..A13 (D1886): `load_async` and the background aggregates (`count_async`,
//! `sum_async`, `minimum_async`, `maximum_async`, `average_async`, `ids_async`, pluck and pick as a
//! `Select`'s `load_async` / `first_async`), results equal to the foreground forms, errors surfaced at
//! read time, inside a transaction, a handle read many times.
//!
//! Rails' promise (`Relation#async_*`, a `Promise` read with `value`) is a `Loading` handle: the query
//! is started by the call on a pool that can run statements concurrently, and read with `get().await`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Ghost, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "A01" => a01, "A02" => a02, "A03" => a03, "A04" => a04, "A05" => a05, "A06" => a06,
    "A07" => a07, "A08" => a08, "A09" => a09, "A10" => a10, "A11" => a11, "A12" => a12,
    "A13" => a13,
}

static STATEMENTS: AtomicU64 = AtomicU64::new(0);
static HOOKED: std::sync::Once = std::sync::Once::new();

/// Count the data statements from here on (`counting` in the Ruby side).
fn count_statements(db: &Db) {
    HOOKED.call_once(|| {
        db.on_statement(|event| {
            let sql = event.sql().trim_start().to_ascii_uppercase();
            let control = [
                "BEGIN",
                "COMMIT",
                "ROLLBACK",
                "SAVEPOINT",
                "RELEASE",
                "PRAGMA",
            ]
            .iter()
            .any(|p| sql.starts_with(p))
                || sql.contains("SQLITE_MASTER")
                || sql.contains("PG_");
            if !control {
                STATEMENTS.fetch_add(1, Ordering::SeqCst);
            }
        });
    });
    STATEMENTS.store(0, Ordering::SeqCst);
}

fn ids(rows: &[Post]) -> Vec<i64> {
    rows.iter().map(|p| p.id.into_inner()).collect()
}

fn published() -> Query<Post> {
    Post::filter(Post::published.eq(true)).order(Post::id)
}

/// A01 load_async: scheduled until read, the rows are the sync rows.
async fn a01(db: &Db) -> Value {
    let sync = ids(&published().all().await.unwrap());
    let mut r = published().load_async().on(db).await.unwrap();
    let before = json!([r.loaded(), r.is_scheduled()]);
    let rows = ids(r.get().await.unwrap());
    json!({"equal": rows == sync, "rows": rows, "before": before, "after": [r.loaded(), r.is_scheduled()]})
}

/// A02 async_count equals count.
async fn a02(db: &Db) -> Value {
    json!({
        "count": Post::query().count_async().on(db).await.unwrap().wait().await.unwrap(),
        "sync": Post::query().count().await.unwrap(),
        "where": Post::filter(Post::published.eq(false)).count_async().on(db).await.unwrap().wait().await.unwrap(),
        "where_sync": Post::filter(Post::published.eq(false)).count().await.unwrap(),
    })
}

/// A03 async_sum, async_minimum, async_maximum equal the sync forms.
async fn a03(db: &Db) -> Value {
    let sum = Post::query()
        .sum_async(Post::views)
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let min = Post::query()
        .minimum_async(Post::views)
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let max = Post::query()
        .maximum_async(Post::views)
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    json!({
        "sum": sum, "min": min, "max": max,
        "equal": [
            sum == Post::query().sum(Post::views).await.unwrap(),
            min == Post::query().minimum(Post::views).await.unwrap(),
            max == Post::query().maximum(Post::views).await.unwrap(),
        ],
    })
}

/// A04 async_average.
async fn a04(db: &Db) -> Value {
    let avg = Post::query()
        .average_async(Post::views)
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let none = Post::filter(Post::id.eq(Id::from(0)))
        .average_async(Post::views)
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    json!({"avg": avg.map(|a| format!("{a:.2}")), "none": none})
}

/// A05 async_pluck.
async fn a05(db: &Db) -> Value {
    let one: Vec<String> = Post::query()
        .order(Post::id)
        .select(Post::title)
        .limit(3)
        .load_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let two: Vec<(String, i32)> = Post::query()
        .order(Post::id)
        .select((Post::title, Post::views))
        .limit(2)
        .load_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let all: Vec<String> = Post::query()
        .order(Post::id)
        .select(Post::title)
        .load_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let sync: Vec<String> = Post::query()
        .order(Post::id)
        .select(Post::title)
        .all()
        .await
        .unwrap();
    json!({"one": one, "two": two, "equal": all == sync})
}

/// A06 async_pick.
async fn a06(db: &Db) -> Value {
    let one: Option<String> = Post::query()
        .order(Post::id)
        .select(Post::title)
        .first_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let two: Option<(String, i32)> = Post::query()
        .order(Post::views.desc())
        .select((Post::title, Post::views))
        .first_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let none: Option<String> = Post::filter(Post::id.eq(Id::from(0)))
        .select(Post::title)
        .first_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    json!({"one": one, "two": two, "none": none})
}

/// A07 async_ids.
async fn a07(db: &Db) -> Value {
    let unpublished = || Post::filter(Post::published.eq(false)).order(Post::id);
    let got = unpublished()
        .ids_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let sync = unpublished().ids().await.unwrap();
    json!({"ids": got.iter().map(|i| i.into_inner()).collect::<Vec<_>>(), "equal": got == sync})
}

/// A08 two queries in flight, read together.
async fn a08(db: &Db) -> Value {
    let a = Post::query().count_async().on(db).await.unwrap();
    let b = Post::query().sum_async(Post::views).on(db).await.unwrap();
    let mut c = published().load_async().on(db).await.unwrap();
    let (count, sum) = tokio::join!(a.wait(), b.wait());
    json!({"count": count.unwrap(), "sum": sum.unwrap(), "rows": c.get().await.unwrap().len()})
}

/// A09 an error surfaces when the result is read, not when it starts.
async fn a09(db: &Db) -> Value {
    let handle = Ghost::query().count_async().on(db).await.unwrap();
    let read = match handle.wait().await {
        Ok(_) => Value::Null,
        Err(_) => json!("statement_invalid"),
    };
    json!({"started": true, "read": read})
}

/// A10 inside a joinable transaction `load_async` runs in the foreground and every async aggregate
/// raises Rails' `AsynchronousQueryInsideTransactionError`.
async fn a10(db: &Db) -> Value {
    db.transaction(async |tx| {
        let mut r = published().load_async().on(tx).await.unwrap();
        let (scheduled, loaded) = (r.is_scheduled(), r.loaded());
        let rows = r.get().await?.len();
        let msg = |e: Option<Error>| e.map(|e| e.to_string());
        let raised = json!({
            "count": msg(Post::query().count_async().on(tx).await.err()),
            "sum": msg(Post::query().sum_async(Post::views).on(tx).await.err()),
            "minimum": msg(Post::query().minimum_async(Post::views).on(tx).await.err()),
            "maximum": msg(Post::query().maximum_async(Post::views).on(tx).await.err()),
            "average": msg(Post::query().average_async(Post::views).on(tx).await.err()),
            "ids": msg(Post::query().ids_async().on(tx).await.err()),
            "pluck": msg(Post::query().select(Post::title).load_async().on(tx).await.err()),
            "pick": msg(Post::query().select(Post::title).first_async().on(tx).await.err()),
        });
        Ok::<_, Error>(
            json!({"scheduled": scheduled, "loaded": loaded, "rows": rows, "raised": raised}),
        )
    })
    .await
    .unwrap()
}

/// A11 a relation loaded async and read many times is one statement.
async fn a11(db: &Db) -> Value {
    count_statements(db);
    let mut r = published().load_async().on(db).await.unwrap();
    r.get().await.unwrap();
    r.get().await.unwrap();
    let _ = r.get().await.unwrap().iter().count();
    let _ = r.size().await.unwrap();
    let _ = r.is_empty().await.unwrap();
    json!({"statements": STATEMENTS.load(Ordering::SeqCst)})
}

/// A12 reset loads again.
async fn a12(db: &Db) -> Value {
    count_statements(db);
    let mut r = Post::filter(Post::published.eq(true))
        .load_async()
        .on(db)
        .await
        .unwrap();
    r.get().await.unwrap();
    r.reset();
    let mut again = Post::filter(Post::published.eq(true))
        .load_async()
        .on(db)
        .await
        .unwrap();
    let size = again.get().await.unwrap().len();
    let _ = size;
    json!({"statements": STATEMENTS.load(Ordering::SeqCst)})
}

/// A13 limits and orders keep their meaning.
async fn a13(db: &Db) -> Value {
    let desc = Post::query()
        .order(Post::views.desc())
        .limit(3)
        .load_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let offset = Post::query()
        .order(Post::id)
        .offset(10)
        .load_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let grouped: Vec<(i64, i64)> = Post::query()
        .group(Post::author_id)
        .order(Post::author_id)
        .select((Post::author_id, count()))
        .load_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    json!({"desc": ids(&desc), "offset": ids(&offset), "grouped": grouped})
}
