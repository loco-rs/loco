//! One row's environment: a direct connection (fixture, invariants, `pg_stat_activity`), the
//! connection under test (through the fault proxy on PostgreSQL), and the observation of a run.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use loco_orm::error::Dialect;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

use crate::ops::{self, Op};
use crate::proxy::Proxy;

pub struct Env {
    pub pg_url: Option<String>,
    pub dir: PathBuf,
    pub bound: Duration,
    pub seq: std::sync::atomic::AtomicUsize,
}

#[allow(dead_code)]
pub struct Rig {
    pub dialect: Dialect,
    pub direct: Db,
    pub through: Db,
    pub proxy: Option<Proxy>,
    pub url: String,
    pub via: String,
    pub path: Option<PathBuf>,
}

pub enum Outcome {
    Ok(usize),
    Err(Error),
    Panic(String),
    Hang,
}

pub struct Observed {
    pub outcome: Outcome,
    pub elapsed: Duration,
}

impl Observed {
    pub fn label(&self) -> String {
        match &self.outcome {
            Outcome::Ok(_) => "ok".into(),
            Outcome::Err(e) => e.label().into(),
            Outcome::Panic(m) => format!("PANIC {m}"),
            Outcome::Hang => "HANG".into(),
        }
    }
}

/// The options of the connection under test; `tune` adjusts them per scenario.
pub fn through_options(o: ConnectOptions, dialect: Dialect) -> ConnectOptions {
    let o = o.max_connections(2).acquire_timeout(Duration::from_secs(2));
    if dialect == Dialect::Postgres {
        o.client_timeout(Duration::from_secs(5))
    } else {
        o
    }
}

pub async fn open(
    env: &Env,
    row_id: &str,
    dialect: Dialect,
    tune: impl Fn(ConnectOptions) -> ConnectOptions,
) -> Rig {
    match dialect {
        Dialect::Postgres => {
            let url = env.pg_url.clone().expect("ORM_PG_URL is not set");
            let direct = Db::connect_with(ConnectOptions::new(&url).max_connections(3))
                .await
                .unwrap();
            crate::fixture::reset(&direct, dialect).await;
            let (proxy, via) = Proxy::start(&url).await;
            let through =
                Db::connect_with(tune(through_options(ConnectOptions::new(&via), dialect)))
                    .await
                    .unwrap();
            Rig {
                dialect,
                direct,
                through,
                proxy: Some(proxy),
                url,
                via,
                path: None,
            }
        }
        _ => {
            let path = env.dir.join(format!(
                "{row_id}-{}.db",
                env.seq.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            for suffix in ["", "-wal", "-shm", "-journal"] {
                std::fs::remove_file(format!("{}{suffix}", path.display())).ok();
            }
            let url = format!("sqlite://{}?mode=rwc", path.display());
            let direct = Db::connect_with(ConnectOptions::new(&url).max_connections(2))
                .await
                .unwrap();
            crate::fixture::reset(&direct, dialect).await;
            let through =
                Db::connect_with(tune(through_options(ConnectOptions::new(&url), dialect)))
                    .await
                    .unwrap();
            Rig {
                dialect,
                direct,
                through,
                proxy: None,
                via: url.clone(),
                url,
                path: Some(path),
            }
        }
    }
}

/// Run the op on `db` in its own task: a panic and a hang are observations, not crashes.
pub async fn observe(db: &Db, op: &Op, bound: Duration) -> Observed {
    let started = Instant::now();
    let (db, op) = (db.clone(), op.clone());
    let task = tokio::spawn(async move { ops::run(&db, &op).await });
    let abort = task.abort_handle();
    let outcome = match tokio::time::timeout(bound, task).await {
        Err(_) => {
            abort.abort();
            Outcome::Hang
        }
        Ok(Ok(Ok(n))) => Outcome::Ok(n),
        Ok(Ok(Err(e))) => Outcome::Err(e),
        Ok(Err(join)) if join.is_panic() => Outcome::Panic(panic_text(join.into_panic())),
        Ok(Err(join)) => Outcome::Panic(format!("task failed: {join}")),
    };
    Observed {
        outcome,
        elapsed: started.elapsed(),
    }
}

fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(non-string payload)".into())
}

/// Pass criteria 6 and 7: the pool serves a fresh query, and no session is idle in a transaction.
pub async fn recovered(rig: &Rig, through: &Db) -> Result<(), String> {
    let q = tokio::time::timeout(
        Duration::from_secs(5),
        raw::query::<(i64,)>("SELECT 1").one().on(through),
    )
    .await;
    match q {
        Err(_) => return Err("6: the pool hung on a fresh query".into()),
        Ok(Err(e)) => return Err(format!("6: fresh query failed: {e}")),
        Ok(Ok(_)) => {}
    }
    idle_in_tx(rig).await
}

pub async fn idle_in_tx(rig: &Rig) -> Result<(), String> {
    if rig.dialect == Dialect::Postgres {
        let mut left = -1;
        for _ in 0..60 {
            left = raw::query::<(i64,)>(
                "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
                 AND state LIKE 'idle in transaction%' AND pid <> pg_backend_pid()",
            )
            .one()
            .on(&rig.direct)
            .await
            .map_or(-1, |r| r.0);
            if left == 0 {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Err(format!("7: {left} session(s) left idle in a transaction"))
    } else {
        // A leaked transaction on SQLite is a write lock nobody releases.
        let probe = tokio::time::timeout(
            Duration::from_secs(6),
            raw::execute("UPDATE fx SET n = n WHERE id = 1")
                .run()
                .on(&rig.direct),
        )
        .await;
        match probe {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(e)) => Err(format!("7: the write lock is still held: {e}")),
            Err(_) => Err("7: the write lock probe hung".into()),
        }
    }
}

/// What the scenarios do before arming a fault: one query, then let the pool settle.
pub async fn warm_up(db: &Db) {
    crate::scenarios::warm(db).await;
}
