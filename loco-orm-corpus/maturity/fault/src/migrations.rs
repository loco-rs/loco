//! `migration.*` rows: a statement fails inside a migration, two runners race, a runner dies.
use std::time::Duration;

use loco_orm::error::Dialect;
use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

use crate::judge::{self, Findings};
use crate::rig::{self, Env, Rig};
use crate::rows::Row;
use crate::scenarios::{done, Result};

struct Sql(Vec<String>);

impl Change for Sql {
    fn up(&self, s: &mut Schema) {
        for q in &self.0 {
            s.execute(q);
        }
    }
}

fn sql(parts: &[&str]) -> Sql {
    Sql(parts.iter().map(|p| (*p).to_owned()).collect())
}

fn plain(n: usize) -> Migrations {
    let mut m = Migrations::new();
    for i in 1..=n {
        m = m.add(
            20_240_101_000_000 + i as i64,
            &format!("create_fm_{i}"),
            sql(&[&format!("CREATE TABLE fm_{i} (id bigint PRIMARY KEY)")]),
        );
    }
    m
}

async fn count(db: &Db, q: &str) -> i64 {
    raw::query::<(i64,)>(q)
        .one()
        .on(db)
        .await
        .map_or(-1, |r| r.0)
}

async fn table_exists(db: &Db, d: Dialect, name: &str) -> bool {
    let q = if d == Dialect::Postgres {
        format!("SELECT count(*) FROM information_schema.tables WHERE table_schema = current_schema() AND table_name = '{name}'")
    } else {
        format!("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = '{name}'")
    };
    count(db, &q).await > 0
}

async fn ledger(db: &Db) -> i64 {
    // Missing ledger table = nothing recorded.
    count(db, "SELECT count(*) FROM schema_migrations")
        .await
        .max(0)
}

async fn clean(db: &Db) {
    // A previous repeat's dead runner may still be inside its statement on the server.
    raw::execute(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname = current_database() AND pid <> pg_backend_pid()",
    )
    .run().on(db)
    .await
    .ok();
    for t in [
        "fm_1",
        "fm_2",
        "fm_3",
        "fm_4",
        "fm_5",
        "fm_bad",
        "schema_migrations",
        "ar_internal_metadata",
    ] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

async fn fresh(rig: &Rig, n: u32) -> Db {
    let mut o = ConnectOptions::new(&rig.url)
        .max_connections(n)
        .acquire_timeout(Duration::from_secs(20));
    if rig.dialect == Dialect::Postgres {
        o = o.client_timeout(Duration::from_secs(10));
    }
    Db::connect_with(o).await.unwrap()
}

pub async fn failed_stmt(env: &Env, row: &Row, key: &str, d: Dialect) -> Result {
    let rig = rig::open(env, key, d, |o| o).await;
    clean(&rig.direct).await;
    let db = fresh(&rig, 2).await;
    let m = plain(1).add(
        20_240_101_000_100,
        "fails_midway",
        sql(&[
            "CREATE TABLE fm_bad (id bigint PRIMARY KEY)",
            "INSERT INTO fm_bad VALUES (1)",
            "INSERT INTO fm_missing_table VALUES (1)",
        ]),
    );
    let r = Migrator::new(&db, m).up().await;
    let mut f = Findings::default();
    let shown = match &r {
        Ok(_) => {
            f.fail("3: a migration with a failing statement reported success");
            "ok".to_owned()
        }
        Err(e) => {
            judge::check_error(&mut f, row, e);
            e.label().to_owned()
        }
    };
    if table_exists(&rig.direct, d, "fm_bad").await {
        f.fail("5: the failed migration left its table behind (not rolled back whole)");
    }
    if !table_exists(&rig.direct, d, "fm_1").await {
        f.fail("5: the migration before the failing one was not kept");
    }
    let recorded = ledger(&rig.direct).await;
    if recorded != 1 {
        f.fail(format!(
            "5: {recorded} version(s) recorded; only the successful one must be"
        ));
    }
    judge::check_after(&mut f, &rig, &db).await;
    done(f, shown)
}

pub async fn concurrent_runner(env: &Env, row: &Row, key: &str, d: Dialect) -> Result {
    let rig = rig::open(env, key, d, |o| o).await;
    clean(&rig.direct).await;
    let (a, b) = (fresh(&rig, 2).await, fresh(&rig, 2).await);
    let (ma, mb) = (plain(5), plain(5));
    let (ra, rb) = tokio::join!(
        tokio::spawn(async move { Migrator::new(&a, ma).up().await.map(|v| v.len()) }),
        tokio::spawn(async move { Migrator::new(&b, mb).up().await.map(|v| v.len()) }),
    );
    let mut f = Findings::default();
    let mut shown = Vec::new();
    for r in [ra, rb] {
        match r {
            Err(e) => f.fail(format!("1: panic: {e}")),
            Ok(Ok(n)) => shown.push(format!("applied {n}")),
            Ok(Err(e)) => {
                judge::check_error(&mut f, row, &e);
                shown.push(e.label().to_owned());
            }
        }
    }
    // Each migration exactly once: the ledger holds 5 (or fewer only if a runner failed typed and
    // the next run finishes the job).
    let again = fresh(&rig, 2).await;
    if let Err(e) = Migrator::new(&again, plain(5)).up().await {
        f.fail(format!("5: a later run could not finish the job: {e}"));
    }
    let recorded = ledger(&rig.direct).await;
    if recorded != 5 {
        f.fail(format!("5: {recorded} versions recorded, 5 expected"));
    }
    for i in 1..=5 {
        if !table_exists(&rig.direct, d, &format!("fm_{i}")).await {
            f.fail(format!("5: table fm_{i} is missing"));
        }
    }
    judge::check_after(&mut f, &rig, &again).await;
    done(f, shown.join(", "))
}

/// A runner is killed (its future dropped) while a migration statement runs; the next runner
/// finds nothing recorded or half-built, the lock free, and finishes the job.
pub async fn interrupted(env: &Env, row: &Row, key: &str, d: Dialect) -> Result {
    let _ = row;
    let rig = rig::open(env, key, d, |o| o).await;
    clean(&rig.direct).await;
    let victim = fresh(&rig, 2).await;
    let slow = if d == Dialect::Postgres {
        "SELECT pg_sleep(8)".to_owned()
    } else {
        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < 30000000) SELECT count(*) FROM c".to_owned()
    };
    let m = Migrations::new()
        .add(
            20_240_101_000_001,
            "create_fm_1",
            sql(&["CREATE TABLE fm_1 (id bigint PRIMARY KEY)", &slow]),
        )
        .add(
            20_240_101_000_002,
            "create_fm_2",
            sql(&["CREATE TABLE fm_2 (id bigint PRIMARY KEY)"]),
        );
    let task = tokio::spawn({
        let victim = victim.clone();
        async move { Migrator::new(&victim, m).up().await.map(|_| ()) }
    });
    tokio::time::sleep(Duration::from_millis(400)).await;
    task.abort();
    let _ = task.await;
    victim.close().await;
    let mut f = Findings::default();
    let next = fresh(&rig, 2).await;
    let started = std::time::Instant::now();
    let r =
        tokio::time::timeout(Duration::from_secs(20), Migrator::new(&next, plain(2)).up()).await;
    let shown = match r {
        Err(_) => {
            f.fail("2: the next runner did not finish within 20 s of the dead one (lock or write lock still held)");
            "hang".to_owned()
        }
        Ok(Err(e)) => {
            f.fail(format!("5: the next runner failed: {e}"));
            e.label().to_owned()
        }
        Ok(Ok(v)) => {
            if started.elapsed() > Duration::from_secs(3) {
                f.fail(format!(
                    "5: the dropped runner's statement kept running: the next runner waited {} ms for its lock",
                    started.elapsed().as_millis()
                ));
            }
            format!(
                "rerun applied {} in {}ms",
                v.len(),
                started.elapsed().as_millis()
            )
        }
    };
    let recorded = ledger(&rig.direct).await;
    if recorded != 2 {
        f.fail(format!(
            "5: {recorded} versions recorded after the rerun, 2 expected"
        ));
    }
    judge::check_after(&mut f, &rig, &next).await;
    done(f, shown)
}
