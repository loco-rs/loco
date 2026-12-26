//! What the single-task timing loop cannot show (batch 2): throughput and latency with many tasks on
//! one pool, and a bulk insert of 1,000 rows. loco-orm against raw sqlx, on the same statements.
//!
//!   loco-orm-bench --extra --out bench-extra.json [--pg]
//!
//! Concurrency: 8, 32 and 128 tasks share one pool (16 connections on both sides) and each runs the
//! operation back to back; the report is operations per second over the wall clock and the p50 and p99
//! of the per-call latency. Bulk: one `insert_all` of 1,000 rows against one multi-row `INSERT` by hand,
//! microseconds per batch (median of `RUNS`). A multi-thread runtime runs it, so tasks really overlap.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

use serde_json::{json, Value};

use crate::common::{self, Backend, Target, SEEDED_POSTS, USERS};
use crate::loco::{Post, User};
use crate::raw_sqlx::{self, decode_all, decode_one};

/// Connections in the one pool every task shares, on both contenders.
pub(crate) const POOL: u32 = 16;
/// Concurrent tasks measured.
const TASKS: [usize; 3] = [8, 32, 128];
/// Calls per task and level: enough to see the tail, small enough that b3 stays a short run.
const CALLS_PER_TASK: usize = 200;
/// Rows of one bulk insert.
const BULK_ROWS: usize = 1_000;
/// Bulk batches per timed run.
const BULK_BATCHES: usize = 5;

/// The concurrent operations: the first four of the single-task list (b1 find, b2 list, b3 insert, b4 update).
pub(crate) const OPS: [(&str, &str); 4] = [
    ("b1_find_by_pk", "find by pk"),
    ("b2_list_100", "list 100 ordered"),
    ("b3_insert", "insert one"),
    ("b4_update_one_column", "update one column"),
];

/// A boxed future: the call of one task, one operation.
pub(crate) type Call = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
/// One operation as a function of `(task, call index)`.
pub(crate) type Work = Arc<dyn Fn(usize, usize) -> Call + Send + Sync>;

/// Throughput and latency of one level.
struct Stats {
    ops_per_s: f64,
    p50_us: f64,
    p99_us: f64,
}

/// Run `calls` per task on `tasks` tasks of `work`, all started together.
async fn drive(tasks: usize, calls: usize, work: &Work) -> Result<Stats, String> {
    let start = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for task in 0..tasks {
        let work = Arc::clone(work);
        set.spawn(async move {
            let mut latencies = Vec::with_capacity(calls);
            for i in 0..calls {
                let t = Instant::now();
                work(task, i).await?;
                latencies.push(t.elapsed().as_secs_f64() * 1e6);
            }
            Ok::<_, String>(latencies)
        });
    }
    let mut all = Vec::with_capacity(tasks * calls);
    while let Some(joined) = set.join_next().await {
        all.extend(joined.map_err(|e| e.to_string())??);
    }
    let wall = start.elapsed().as_secs_f64();
    all.sort_by(f64::total_cmp);
    let at = |q: f64| all[((all.len() - 1) as f64 * q).round() as usize];
    Ok(Stats {
        ops_per_s: all.len() as f64 / wall,
        p50_us: at(0.50),
        p99_us: at(0.99),
    })
}

fn json_of(s: &Stats) -> Value {
    json!({
        "ops_per_s": (s.ops_per_s * 10.0).round() / 10.0,
        "p50_us": (s.p50_us * 10.0).round() / 10.0,
        "p99_us": (s.p99_us * 10.0).round() / 10.0,
    })
}

/// loco-orm: the four operations over one `Db`.
pub(crate) fn loco_work(db: &loco_orm::Db, op: usize) -> Work {
    use loco_orm::prelude::*;
    let db = db.clone();
    let sink = USERS as i64 + 1;
    Arc::new(move |task, i| {
        let db = db.clone();
        Box::pin(async move {
            let e = |e: loco_orm::Error| e.to_string();
            match op {
                0 => {
                    let id = ((task * 31 + i) % SEEDED_POSTS as usize) as i64 + 1;
                    let post = Post::find(Id::<Post>::new(id)).on(&db).await.map_err(e)?;
                    std::hint::black_box(post);
                }
                1 => {
                    let posts = Post::query()
                        .order(Post::id)
                        .limit(100)
                        .all()
                        .on(&db)
                        .await
                        .map_err(e)?;
                    std::hint::black_box(posts);
                }
                2 => {
                    let post = Post::new()
                        .set(Post::user_id, Id::<User>::new(sink))
                        .set(Post::title, format!("c{task}-{i}"))
                        .create()
                        .on(&db)
                        .await
                        .map_err(e)?;
                    std::hint::black_box(post);
                }
                _ => {
                    // One post per task: tasks never fight over a row, they fight over the pool.
                    let post = Post::find(Id::<Post>::new(task as i64 + 1))
                        .on(&db)
                        .await
                        .map_err(e)?;
                    let post = post
                        .change()
                        .set(Post::title, format!("u{task}-{i}"))
                        .update()
                        .on(&db)
                        .await
                        .map_err(e)?;
                    std::hint::black_box(post);
                }
            }
            Ok(())
        })
    })
}

/// raw sqlx, on whichever pool: the same statements, hand-written, the same decode.
macro_rules! sqlx_work {
    ($pool:expr, $find:literal, $update:literal, $insert:literal, $op:expr) => {{
        let pool = $pool.clone();
        let op: usize = $op;
        let sink = USERS as i64 + 1;
        let work: Work = Arc::new(move |task, i| {
            let pool = pool.clone();
            Box::pin(async move {
                let e = |e: sqlx::Error| e.to_string();
                match op {
                    0 => {
                        let id = ((task * 31 + i) % SEEDED_POSTS as usize) as i64 + 1;
                        let row = sqlx::query($find).bind(id).fetch_one(&pool).await.map_err(e)?;
                        let post: raw_sqlx::Post = decode_one(&row).map_err(e)?;
                        std::hint::black_box(post);
                    }
                    1 => {
                        let rows = sqlx::query(
                            "SELECT id, user_id, title, body, votes FROM bench_posts ORDER BY id LIMIT 100",
                        )
                        .fetch_all(&pool)
                        .await
                        .map_err(e)?;
                        let posts: Vec<raw_sqlx::Post> = decode_all(&rows).map_err(e)?;
                        std::hint::black_box(posts);
                    }
                    2 => {
                        let row = sqlx::query($insert)
                            .bind(sink)
                            .bind(format!("c{task}-{i}"))
                            .fetch_one(&pool)
                            .await
                            .map_err(e)?;
                        let post: raw_sqlx::Post = decode_one(&row).map_err(e)?;
                        std::hint::black_box(post);
                    }
                    _ => {
                        let row = sqlx::query($find)
                            .bind(task as i64 + 1)
                            .fetch_one(&pool)
                            .await
                            .map_err(e)?;
                        let post: raw_sqlx::Post = decode_one(&row).map_err(e)?;
                        let row = sqlx::query($update)
                            .bind(format!("u{task}-{i}"))
                            .bind(task as i64 + 1)
                            .fetch_one(&pool)
                            .await
                            .map_err(e)?;
                        let post2: raw_sqlx::Post = decode_one(&row).map_err(e)?;
                        std::hint::black_box((post, post2));
                    }
                }
                Ok(())
            })
        });
        work
    }};
}

/// The floor's pool, one per backend.
pub(crate) enum Floor {
    Sqlite(sqlx::SqlitePool),
    Postgres(sqlx::PgPool),
}

impl Floor {
    pub(crate) async fn connect(t: &Target) -> Result<Self, String> {
        match t.backend {
            Backend::Sqlite => raw_sqlx::sqlite_pool_sized(t, Some(POOL))
                .await
                .map(Floor::Sqlite),
            Backend::Postgres => raw_sqlx::postgres_pool_sized(t, Some(POOL))
                .await
                .map(Floor::Postgres),
        }
        .map_err(|e| e.to_string())
    }

    pub(crate) fn work(&self, op: usize) -> Work {
        match self {
            Floor::Sqlite(pool) => sqlx_work!(
                pool,
                "SELECT id, user_id, title, body, votes FROM bench_posts WHERE id = ?1",
                "UPDATE bench_posts SET title = ?1 WHERE id = ?2 RETURNING id, user_id, title, body, votes",
                "INSERT INTO bench_posts (user_id, title) VALUES (?1, ?2) RETURNING id, user_id, title, body, votes",
                op
            ),
            Floor::Postgres(pool) => sqlx_work!(
                pool,
                "SELECT id, user_id, title, body, votes FROM bench_posts WHERE id = $1",
                "UPDATE bench_posts SET title = $1 WHERE id = $2 RETURNING id, user_id, title, body, votes",
                "INSERT INTO bench_posts (user_id, title) VALUES ($1, $2) RETURNING id, user_id, title, body, votes",
                op
            ),
        }
    }

    /// One multi-row `INSERT` of [`BULK_ROWS`] rows, by hand.
    async fn bulk(&self, batch: usize) -> Result<(), String> {
        let sink = USERS as i64 + 1;
        let postgres = matches!(self, Floor::Postgres(_));
        let mut sql = String::from("INSERT INTO bench_posts (user_id, title) VALUES ");
        for row in 0..BULK_ROWS {
            if row > 0 {
                sql.push(',');
            }
            if postgres {
                let _ = std::fmt::Write::write_fmt(
                    &mut sql,
                    format_args!("(${}, ${})", row * 2 + 1, row * 2 + 2),
                );
            } else {
                sql.push_str("(?, ?)");
            }
        }
        macro_rules! run {
            ($pool:expr) => {{
                let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
                for row in 0..BULK_ROWS {
                    q = q.bind(sink).bind(format!("bulk {batch}-{row}"));
                }
                let done = q.execute($pool).await.map_err(|e| e.to_string())?;
                done.rows_affected()
            }};
        }
        let inserted = match self {
            Floor::Sqlite(pool) => run!(pool),
            Floor::Postgres(pool) => run!(pool),
        };
        if inserted == BULK_ROWS as u64 {
            Ok(())
        } else {
            Err(format!(
                "bulk insert wrote {inserted} rows, not {BULK_ROWS}"
            ))
        }
    }
}

/// `Post::insert_all` of [`BULK_ROWS`] rows.
async fn loco_bulk(db: &loco_orm::Db, batch: usize) -> Result<(), String> {
    use loco_orm::prelude::*;
    let sink = USERS as i64 + 1;
    let rows = (0..BULK_ROWS).map(|row| {
        Post::new()
            .set(Post::user_id, Id::<User>::new(sink))
            .set(Post::title, format!("bulk {batch}-{row}"))
    });
    let inserted = Post::insert_all(rows)
        .run()
        .on(db)
        .await
        .map_err(|e| e.to_string())?;
    if inserted == BULK_ROWS as u64 {
        Ok(())
    } else {
        Err(format!(
            "bulk insert wrote {inserted} rows, not {BULK_ROWS}"
        ))
    }
}

/// Microseconds per batch of [`BULK_BATCHES`] batches, for each of `runs` runs.
async fn time_bulk<F, Fut>(runs: usize, mut batch: F) -> Result<Vec<f64>, String>
where
    F: FnMut(usize) -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    let mut samples = Vec::with_capacity(runs);
    for run in 0..runs {
        let start = Instant::now();
        for b in 0..BULK_BATCHES {
            batch(run * BULK_BATCHES + b).await?;
        }
        samples.push(start.elapsed().as_secs_f64() * 1e6 / BULK_BATCHES as f64);
    }
    Ok(samples)
}

/// Measure one backend: the concurrency levels, then the bulk insert.
async fn backend(t: &Target) -> Result<Value, String> {
    common::verify_seed(t).await?;
    let db = loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(t.url.clone()).max_connections(POOL),
    )
    .await
    .map_err(|e| e.to_string())?;
    let floor = Floor::connect(t).await?;
    let mut concurrent = serde_json::Map::new();
    for (op, (key, label)) in OPS.iter().enumerate() {
        let mut levels = serde_json::Map::new();
        for tasks in TASKS {
            eprintln!("  {} {label} x{tasks} tasks", t.backend.name());
            // Warm up (connections, prepared statements), then measure; sides alternate so noise is shared.
            drive(tasks.min(8), 20, &loco_work(&db, op)).await?;
            drive(tasks.min(8), 20, &floor.work(op)).await?;
            let loco = drive(tasks, CALLS_PER_TASK, &loco_work(&db, op)).await?;
            let sqlx = drive(tasks, CALLS_PER_TASK, &floor.work(op)).await?;
            levels.insert(
                tasks.to_string(),
                json!({
                    "loco-orm": json_of(&loco),
                    "sqlx": json_of(&sqlx),
                    "throughput_ratio": ((loco.ops_per_s / sqlx.ops_per_s) * 1000.0).round() / 1000.0,
                }),
            );
        }
        concurrent.insert((*key).to_owned(), Value::Object(levels));
    }
    eprintln!("  {} bulk insert {BULK_ROWS} rows", t.backend.name());
    // Warm up one batch each, then interleave the runs.
    loco_bulk(&db, 9_000).await?;
    floor.bulk(9_000).await?;
    let loco_us = time_bulk(common::RUNS, |b| loco_bulk(&db, b)).await?;
    let sqlx_us = time_bulk(common::RUNS, |b| floor.bulk(b)).await?;
    let (loco_us, sqlx_us) = (common::median(&loco_us), common::median(&sqlx_us));
    Ok(json!({
        "concurrent": concurrent,
        "bulk_insert_1000": {
            "loco-orm": (loco_us * 10.0).round() / 10.0,
            "sqlx": (sqlx_us * 10.0).round() / 10.0,
            "ratio": ((loco_us / sqlx_us) * 1000.0).round() / 1000.0,
        },
    }))
}

/// `--extra`: every backend available, the report as JSON at `out`.
pub async fn run(out: &str) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("loco-orm-extra-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut report = serde_json::Map::new();
    let sqlite = common::prepare_sqlite(&dir, "extra").await?;
    report.insert("sqlite".into(), backend(&sqlite).await?);
    if let Some(url) = std::env::var("ORM_PG_URL").ok().filter(|s| !s.is_empty()) {
        let pg = common::prepare_postgres(&url).await?;
        report.insert("postgres".into(), backend(&pg).await?);
    }
    report.insert("pool_connections".into(), json!(POOL));
    report.insert("calls_per_task".into(), json!(CALLS_PER_TASK));
    report.insert("bulk_rows".into(), json!(BULK_ROWS));
    let text = serde_json::to_string_pretty(&Value::Object(report)).map_err(|e| e.to_string())?;
    std::fs::write(out, &text).map_err(|e| format!("cannot write {out}: {e}"))?;
    println!("{text}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
