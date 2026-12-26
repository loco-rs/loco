//! asyncx2 steps B01..B06 (D2110): `load_async` over a preload, several background queries read
//! out of order, promises chained with `then`, a failed promise, empty and multi-column forms,
//! a joined relation.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Once;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Ghost, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "B01" => b01, "B02" => b02, "B03" => b03, "B04" => b04, "B05" => b05, "B06" => b06 }

static STATEMENTS: AtomicUsize = AtomicUsize::new(0);
static HOOK: Once = Once::new();

/// Data statements sent while `run` runs, background tasks included.
async fn counted<T>(db: &Db, run: impl IntoFuture<Output = T>) -> (T, usize) {
    HOOK.call_once(|| {
        db.on_statement(|e| {
            let sql = e.sql().trim_start().to_ascii_lowercase();
            if ["select", "insert", "update", "delete"]
                .iter()
                .any(|w| sql.starts_with(w))
            {
                STATEMENTS.fetch_add(1, Ordering::SeqCst);
            }
        });
    });
    let before = STATEMENTS.load(Ordering::SeqCst);
    let out = run.await;
    (out, STATEMENTS.load(Ordering::SeqCst) - before)
}

/// B01 `load_async` with a preload: the association is read with the load.
async fn b01(db: &Db) -> Value {
    let (rows, statements) = counted(db, async {
        Post::query()
            .includes(Post::author)
            .order(Post::id)
            .load_async()
            .on(db)
            .await
            .unwrap()
            .wait()
            .await
            .unwrap()
    })
    .await;
    let (names, after) = counted(db, async {
        rows.iter()
            .map(|p| p.author().name.clone())
            .collect::<Vec<_>>()
    })
    .await;
    let nested = Author::query()
        .includes(Author::posts)
        .order(Author::id)
        .load_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let nested: Vec<Value> = nested
        .iter()
        .map(|a| {
            let mut t: Vec<String> = a.posts().iter().map(|p| p.title.clone()).collect();
            t.sort();
            json!([a.name, t])
        })
        .collect();
    json!({"rows": rows.len(), "statements": statements, "names": names, "after_statements": after, "nested": nested})
}

/// B02 several background queries, read in the opposite order.
async fn b02(db: &Db) -> Value {
    let count = Post::query().count_async().on(db).await.unwrap();
    let sum = Post::query().sum_async(Post::views).on(db).await.unwrap();
    let pluck = Post::filter(Post::published.eq(true))
        .order(Post::id)
        .select(Post::title)
        .load_async()
        .on(db)
        .await
        .unwrap();
    let rows = Post::filter(Post::author_id.eq(Id::new(1)))
        .order(Post::id)
        .load_async()
        .on(db)
        .await
        .unwrap();
    let rows: Vec<String> = rows
        .wait()
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    json!({"rows": rows, "pluck": pluck.wait().await.unwrap(), "sum": sum.wait().await.unwrap(), "count": count.wait().await.unwrap()})
}

/// B03 promises chained with `then`. Whether one is still pending before the read depends on the clock; after it, none is.
async fn b03(db: &Db) -> Value {
    let doubled = Post::query().count_async().on(db).await.unwrap();
    let doubled = doubled.then(|n| n * 2).then(|n| n + 1);
    let mut count = Post::query().count_async().on(db).await.unwrap();
    let plain = *count.get().await.unwrap();
    let pending = count.is_scheduled();
    let pluck = Post::filter(Post::author_id.eq(Id::new(2)))
        .order(Post::id)
        .select(Post::title)
        .load_async()
        .on(db)
        .await
        .unwrap()
        .then(|t| t.into_iter().map(|s| s.to_uppercase()).collect::<Vec<_>>());
    json!({"doubled": doubled.wait().await.unwrap(), "count": plain, "pending_after": pending, "pluck": pluck.wait().await.unwrap()})
}

/// B04 a failed promise: the error shows at the read, the `then` never runs.
async fn b04(db: &Db) -> Value {
    static RAN: AtomicBool = AtomicBool::new(false);
    let promise = Ghost::query()
        .count_async()
        .on(db)
        .await
        .unwrap()
        .then(|n| {
            RAN.store(true, Ordering::SeqCst);
            n
        });
    let error = match promise.wait().await {
        Ok(_) => Value::Null,
        Err(_) => json!("statement_invalid"),
    };
    json!({"error": error, "then_ran": RAN.load(Ordering::SeqCst), "after": Post::query().count_async().on(db).await.unwrap().wait().await.unwrap()})
}

/// B05 empty results and multi-column forms.
async fn b05(db: &Db) -> Value {
    let none = || Post::filter(Post::id.eq(Id::from(0)));
    let pairs: Vec<(i64, String)> = Post::query()
        .order(Post::id)
        .select((Post::id, Post::title))
        .limit(3)
        .load_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap()
        .into_iter()
        .map(|(id, t)| (id.into_inner(), t))
        .collect();
    let pick: Option<(String, i32)> = Post::query()
        .order(Post::views.desc())
        .select((Post::title, Post::views))
        .first_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let pick_none: Option<String> = none()
        .select(Post::title)
        .first_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    json!({"count": none().count_async().on(db).await.unwrap().wait().await.unwrap(),
           "sum": none().sum_async(Post::views).on(db).await.unwrap().wait().await.unwrap().unwrap_or(0),
           "min": none().minimum_async(Post::views).on(db).await.unwrap().wait().await.unwrap(),
           "avg": none().average_async(Post::views).on(db).await.unwrap().wait().await.unwrap(),
           "pluck_pairs": pairs, "pick": pick, "pick_none": pick_none})
}

/// B06 a joined relation, a distinct count, ids.
async fn b06(db: &Db) -> Value {
    let joined = Post::query()
        .joins(Post::author)
        .filter(Author::name.eq("bob"))
        .count_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap();
    let distinct = Post::query()
        .select(Post::author_id)
        .distinct()
        .count()
        .await
        .unwrap();
    let ids = Post::filter(Post::published.eq(false))
        .ids_async()
        .on(db)
        .await
        .unwrap()
        .wait()
        .await
        .unwrap()
        .len();
    json!({"joined": joined, "distinct": distinct, "exists": ids})
}
