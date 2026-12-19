//! Concurrency steps 32, 33, 34 and 45 (SPEC section 5, CONVENTIONS section 9) on the typed
//! API. Each step opens its own pool sized for its tasks; every task takes its own connection
//! and all tasks are released together by a barrier. A task retries its whole transaction at
//! most three times on a retryable failure.
//!
//! Step 35 (naive-order deadlock) is not here: SQLite takes one write lock for the whole
//! database, so there is no deadlock to observe (GAPS_concurrency.md).

use std::sync::{Arc, OnceLock};

use loco_orm::prelude::*;
use loco_orm::{ConnectOptions, FixedClock};
use serde_json::{json, Value};
use tokio::sync::Barrier;

use crate::schema::{Follow, Like, Post, User};
use crate::steps_w::{bump_follow_counters, notify, pid, uid, Fail};

/// The database URL of the run, set by `main`.
pub static URL: OnceLock<String> = OnceLock::new();

async fn pool(size: u32) -> Db {
    let now = chrono::NaiveDate::from_ymd_opt(2025, 7, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc();
    let url = URL.get().expect("url").clone();
    Db::connect_with(
        ConnectOptions::new(url)
            .max_connections(size)
            .clock(FixedClock(now)),
    )
    .await
    .expect("connect")
}

fn retryable(label: &str) -> bool {
    matches!(
        label,
        "deadlock" | "serialization_failure" | "lock_timeout" | "statement_timeout" | "busy"
    )
}

/// Run `f` (one whole transaction), retrying it up to three more times when it fails with a
/// retryable label.
async fn attempt<F, Fut>(f: F) -> Result<Value, String>
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = Result<Value, Fail>>,
{
    let mut last = String::new();
    for _ in 0..4 {
        match f().await {
            Ok(v) => return Ok(v),
            Err(Fail(l)) if retryable(&l) => last = l,
            Err(Fail(l)) => return Err(l),
        }
    }
    Err(last)
}

/// `$db` begins, `$body` runs, commit on Ok, rollback on Err.
macro_rules! tx_run {
    ($db:expr, $tx:ident => $body:expr) => {{
        let $tx = $db.begin().await?;
        let r: Result<Value, Fail> = async { $body }.await;
        match r {
            Ok(v) => {
                $tx.commit().await?;
                Ok(v)
            }
            Err(e) => {
                let _ = $tx.rollback().await;
                Err(e)
            }
        }
    }};
}

/// Spawn `n` tasks; each waits at the barrier, then runs `job(k, db)`.
async fn race<F, Fut>(db: &Db, n: usize, job: F) -> Vec<Result<Value, String>>
where
    F: Fn(usize, Db) -> Fut + Send + Sync + 'static,
    Fut: std::future::Future<Output = Result<Value, String>> + Send + 'static,
{
    let barrier = Arc::new(Barrier::new(n));
    let job = Arc::new(job);
    let handles: Vec<_> = (0..n)
        .map(|k| {
            let (b, j, d) = (barrier.clone(), job.clone(), db.clone());
            tokio::spawn(async move {
                d.clone()
                    .scope_with(move || async move {
                        b.wait().await;
                        j(k, d).await
                    })
                    .await
            })
        })
        .collect();
    let mut out = Vec::new();
    for h in handles {
        out.push(h.await.expect("task"));
    }
    out
}

/// One like by `user` of `post`: "created" or "exists".
async fn like_once(db: &Db, user: i64, post: i64) -> Result<Value, String> {
    attempt(|| async {
        tx_run!(db, tx => {
            let inserted = Like::upsert(Like::new().set(Like::user_id, uid(user)).set(Like::post_id, pid(post)))
                .on_conflict((Like::user_id, Like::post_id))
                .ignore()
                .run().on(&tx)
                .await?;
            if inserted == 0 {
                return Ok(json!("exists"));
            }
            Post::counters([pid(post)]).add(Post::likes_count, 1).update().on(&tx).await?;
            let p = Post::find(pid(post)).on(&tx).await?;
            notify(&tx, *p.author_id.get(), user, "like", Some(post)).await?;
            Ok(json!("created"))
        })
    })
    .await
}

async fn likes_summary(db: &Db, post: i64) -> (i64, i64) {
    let p = Post::find(pid(post)).on(db).await.unwrap();
    let rows = Like::filter(Like::post_id.eq(pid(post)))
        .count()
        .on(db)
        .await
        .unwrap();
    (i64::from(p.likes_count), rows)
}

/// 32 concurrent_likes.
pub async fn s32(_db: &Db) -> Value {
    let db = pool(32).await;
    let outs = race(&db, 32, |k, d| async move {
        like_once(&d, 1000 + k as i64, 1).await
    })
    .await;
    assert!(outs.iter().all(Result::is_ok), "{outs:?}");
    let (likes_count, likes_rows) = likes_summary(&db, 1).await;
    json!({"likes_count": likes_count, "likes_rows": likes_rows})
}

/// 33 concurrent_double_like.
pub async fn s33(_db: &Db) -> Value {
    let db = pool(8).await;
    let outs = race(&db, 8, |_, d| async move { like_once(&d, 7, 1).await }).await;
    let count = |s: &str| outs.iter().filter(|o| matches!(o, Ok(v) if v == s)).count();
    let (likes_count, _) = likes_summary(&db, 1).await;
    json!({"created": count("created"), "exists": count("exists"), "likes_count": likes_count})
}

/// 34 concurrent_mutual_follow.
pub async fn s34(_db: &Db) -> Value {
    let db = pool(2).await;
    let outs = race(&db, 2, |k, d| async move {
        let (a, b) = if k == 0 { (5, 7) } else { (7, 5) };
        attempt(|| async {
            tx_run!(d, tx => {
                Follow::new()
                    .set(Follow::follower_id, uid(a))
                    .set(Follow::followee_id, uid(b))
                    .set(Follow::status, "accepted")
                    .set(Follow::accepted_at, tx.now())
                    .create().on(&tx)
                    .await?;
                bump_follow_counters(&tx, a, b).await?;
                Ok(json!(true))
            })
        })
        .await
    })
    .await;
    let committed = outs.iter().filter(|o| o.is_ok()).count();
    let f5 = i64::from(User::find(uid(5)).on(&db).await.unwrap().followers_count);
    let f7 = i64::from(User::find(uid(7)).on(&db).await.unwrap().followers_count);
    json!({"committed": committed, "followers": {"5": f5, "7": f7}})
}

/// 45 timeline_pool_size_1: step 02 on a pool of one connection.
pub async fn s45(_db: &Db) -> Value {
    let db = pool(1).await;
    db.scope_with(|| crate::steps_r::s02(&db)).await
}
