//! How throughput grows with worker threads: the four single-record operations on a runtime of 1,
//! 2 and 4 threads, for loco-orm, raw sqlx and Sea-ORM over pools of the same size.
//!
//!   loco-orm-bench --scale --out bench-scale.json [--only b1]
//!
//! Rounds alternate between the contenders; the report is the median operations per second.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

use crate::common::{self, Target};
use crate::extra::{loco_work, Floor, Work, OPS, POOL};
use crate::seaorm;

/// Worker threads of the runtime.
const THREADS: [usize; 3] = [1, 2, 4];
/// Tasks sharing the pool, the same for every thread count.
const TASKS: usize = 16;
const ROUNDS: usize = 5;
const WARM_UP: Duration = Duration::from_millis(80);
const MEASURED: Duration = Duration::from_millis(150);

/// Operations per second of `work` over about `time`.
async fn rate(time: Duration, work: &Work) -> Result<f64, String> {
    let start = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for task in 0..TASKS {
        let work = Arc::clone(work);
        set.spawn(async move {
            let mut done = 0_usize;
            while start.elapsed() < time {
                work(task, done).await?;
                done += 1;
            }
            Ok::<_, String>(done)
        });
    }
    let mut done = 0;
    while let Some(joined) = set.join_next().await {
        done += joined.map_err(|e| e.to_string())??;
    }
    Ok(done as f64 / start.elapsed().as_secs_f64())
}

/// One backend on the runtime that polls this.
async fn level(t: &Target, threads: usize, only: Option<&str>) -> Result<Value, String> {
    let db = loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(t.url.clone()).max_connections(POOL),
    )
    .await
    .map_err(|e| e.to_string())?;
    let floor = Floor::connect(t).await?;
    let sea = seaorm::connect(t, Some(POOL)).await?;
    let mut ops = Map::new();
    for (op, (key, label)) in OPS.iter().enumerate() {
        if only.is_some_and(|only| !key.starts_with(only)) {
            continue;
        }
        eprintln!("  {} {label}, {threads} threads", t.backend.name());
        let sides = [
            ("loco-orm", loco_work(&db, op)),
            ("sqlx", floor.work(op)),
            ("sea-orm", seaorm::work(&sea, op)),
        ];
        let mut rates = [const { Vec::new() }; 3];
        for (_, work) in &sides {
            rate(WARM_UP, work).await?;
        }
        for _ in 0..ROUNDS {
            for ((_, work), rates) in sides.iter().zip(&mut rates) {
                rates.push(rate(MEASURED, work).await?);
            }
        }
        let row = sides
            .iter()
            .zip(&rates)
            .map(|((name, _), rates)| ((*name).to_owned(), json!(common::median(rates).round())))
            .collect();
        ops.insert((*key).to_owned(), Value::Object(row));
    }
    Ok(Value::Object(ops))
}

/// `--scale`: every backend available, the report as JSON at `out`.
pub fn run(out: &str, only: Option<&str>) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("loco-orm-scale-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut report = Map::new();
    for threads in THREADS {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(threads)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        // Spawned, so that the thread blocking on it does no work of its own.
        let place = dir.clone();
        let only = only.map(str::to_owned);
        let measured = runtime.block_on(runtime.spawn(async move {
            let mut backends = Map::new();
            let sqlite = common::prepare_sqlite(&place, &format!("scale-{threads}")).await?;
            backends.insert(
                "sqlite".into(),
                level(&sqlite, threads, only.as_deref()).await?,
            );
            if let Some(url) = std::env::var("ORM_PG_URL").ok().filter(|s| !s.is_empty()) {
                let pg = common::prepare_postgres(&url).await?;
                backends.insert(
                    "postgres".into(),
                    level(&pg, threads, only.as_deref()).await?,
                );
            }
            Ok::<_, String>(backends)
        }));
        let backends = measured.map_err(|e| e.to_string())??;
        report.insert(threads.to_string(), Value::Object(backends));
    }
    let text = serde_json::to_string_pretty(&Value::Object(report)).map_err(|e| e.to_string())?;
    std::fs::write(out, &text).map_err(|e| format!("cannot write {out}: {e}"))?;
    println!("{text}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
