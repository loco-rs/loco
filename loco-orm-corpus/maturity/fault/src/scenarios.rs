//! One scenario per E value: how the failure is injected, and what is observed.
use std::time::Duration;

use loco_orm::error::Dialect;
use loco_orm::prelude::*;
use loco_orm::raw;

use crate::judge::{self, Findings};
use crate::ops::{self, Op};
use crate::proxy::Mode;
use crate::races;
use crate::rig::{self, Env, Observed, Rig};
use crate::rows::Row;

pub struct Result {
    pub findings: Findings,
    pub observed: String,
    pub todo: bool,
}

const MARKERS: [&[u8]; 4] = [b"/*S0*/", b"/*S1*/", b"/*S2*/", b"/*S3*/"];

fn dialect(row: &Row) -> Dialect {
    if row.d == "postgres" {
        Dialect::Postgres
    } else {
        Dialect::Sqlite
    }
}

fn violation(e: &str) -> Option<&str> {
    e.strip_prefix("violation.")
}

pub(crate) async fn warm(db: &Db) {
    raw::query::<(i64,)>("SELECT 1").one().on(db).await.unwrap();
    // Let the pool finish what it does when a connection comes back before a fault is armed.
    tokio::time::sleep(Duration::from_millis(100)).await;
}

pub(crate) fn done(findings: Findings, observed: String) -> Result {
    Result {
        findings,
        observed,
        todo: false,
    }
}

fn todo(why: &str) -> Result {
    let mut f = Findings::default();
    f.notes.push(format!("not implemented: {why}"));
    Result {
        findings: f,
        observed: "todo".into(),
        todo: true,
    }
}

pub async fn run(env: &Env, row: &Row) -> Result {
    let d = dialect(row);
    let mut op = ops::op(&row.op, violation(&row.e));
    if row.op == "bulk_write"
        && matches!(
            row.e.as_str(),
            "conn.drop_mid_stmt" | "conn.blackhole" | "server.restart"
        )
    {
        op = ops::bulk_single();
    }
    let key = row.id.replace('.', "_");
    match row.e.as_str() {
        "none" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            plain(env, row, &op, &rig).await
        }
        e if violation(e).is_some() => {
            let rig = rig::open(env, &key, d, |o| o).await;
            plain(env, row, &op, &rig).await
        }
        "net.delay" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            rig.proxy
                .as_ref()
                .unwrap()
                .mode(Mode::Delay(Duration::from_millis(50)));
            warm(&rig.through).await;
            plain(env, row, &op, &rig).await
        }
        "conn.drop_before_stmt" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            warm(&rig.through).await;
            rig.proxy.as_ref().unwrap().close_all();
            tokio::time::sleep(Duration::from_millis(150)).await;
            plain(env, row, &op, &rig).await
        }
        "conn.drop_mid_stmt" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            warm(&rig.through).await;
            rig.proxy.as_ref().unwrap().mode(Mode::CutOn {
                pattern: MARKERS[0],
                forward: false,
            });
            plain(env, row, &op, &rig).await
        }
        "conn.drop_mid_result" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            if op.name == "single_write" {
                op.stmts[0] = op.stmts[0].replace(" /*S0*/", " RETURNING id /*S0*/");
            }
            warm(&rig.through).await;
            let n = match op.name {
                "streamed_read" => 3000,
                "single_write" => 40,
                _ => 60,
            };
            rig.proxy.as_ref().unwrap().mode(Mode::CutDownAfter(n));
            plain(env, row, &op, &rig).await
        }
        "conn.drop_mid_tx" => {
            let mut f = Findings::default();
            let mut seen = Vec::new();
            #[allow(clippy::needless_range_loop)] // i also names the statement cut point
            for i in 1..op.stmts.len().min(MARKERS.len()) {
                let rig = rig::open(env, &format!("{key}_{i}"), d, |o| o).await;
                warm(&rig.through).await;
                rig.proxy.as_ref().unwrap().mode(Mode::CutOn {
                    pattern: MARKERS[i],
                    forward: false,
                });
                let r = plain(env, row, &op, &rig).await;
                f.fails.extend(
                    r.findings
                        .fails
                        .into_iter()
                        .map(|m| format!("[cut at S{i}] {m}")),
                );
                f.notes.extend(r.findings.notes);
                seen.push(format!("S{i}:{}", r.observed));
            }
            done(f, seen.join(" "))
        }
        "conn.drop_during_commit" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            warm(&rig.through).await;
            rig.proxy.as_ref().unwrap().mode(Mode::CutOn {
                pattern: b"COMMIT",
                forward: true,
            });
            plain(env, row, &op, &rig).await
        }
        "conn.blackhole" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            warm(&rig.through).await;
            rig.proxy.as_ref().unwrap().mode(Mode::Blackhole);
            let bound = Duration::from_secs(12);
            let obs = rig::observe(&rig.through, &op, bound).await;
            rig.proxy.as_ref().unwrap().pass();
            finish(row, &op, obs, bound, &rig, &rig.through).await
        }
        "server.down" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            warm(&rig.through).await;
            rig.proxy.as_ref().unwrap().stop();
            let bound = Duration::from_millis(3500);
            let obs = rig::observe(&rig.through, &op, bound).await;
            rig.proxy.as_ref().unwrap().restart().await;
            finish(row, &op, obs, bound, &rig, &rig.through).await
        }
        "server.restart" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            warm(&rig.through).await;
            let proxy = rig.proxy.as_ref().unwrap();
            proxy.stop();
            let obs = {
                let back = async {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    proxy.restart().await;
                };
                let (obs, ()) = tokio::join!(rig::observe(&rig.through, &op, env.bound), back);
                obs
            };
            finish(row, &op, obs, env.bound, &rig, &rig.through).await
        }
        "pool.exhausted" => {
            let rig = rig::open(env, &key, d, |o| {
                o.max_connections(1)
                    .acquire_timeout(Duration::from_millis(300))
            })
            .await;
            let held = rig.through.begin().await.unwrap();
            let obs = rig::observe(&rig.through, &op, env.bound).await;
            drop(held);
            tokio::time::sleep(Duration::from_millis(200)).await;
            finish(row, &op, obs, Duration::from_secs(3), &rig, &rig.through).await
        }
        "pool.closed" => {
            let rig = rig::open(env, &key, d, |o| o).await;
            rig.through.close().await;
            let obs = rig::observe(&rig.through, &op, env.bound).await;
            // The pool is closed on purpose: criterion 6 is judged on a fresh handle.
            finish(row, &op, obs, env.bound, &rig, &rig.direct).await
        }
        "sqlite.busy" => crate::scenarios3::busy(env, row, &key, op).await,
        "sqlite.busy_snapshot" => crate::scenarios3::busy_snapshot(env, row, &key, op).await,
        "stmt_timeout" => crate::scenarios2::stmt_timeout(env, row, &key, op).await,
        "lock_timeout" => crate::scenarios2::lock_timeout(env, row, &key, op).await,
        "deadlock" => crate::scenarios2::deadlock(env, row, &key, op).await,
        "serialization_failure" => crate::scenarios2::serialization(env, row, &key, op).await,
        "read_only_write" => crate::scenarios2::read_only_write(env, row, &key, d, op).await,
        "schema.changed_under_cache" => {
            crate::scenarios2::schema_changed(env, row, &key, d, op).await
        }
        e if races::kind(e).is_some() => {
            races::scenario(env, row, &key, d, races::kind(e).unwrap()).await
        }
        "migration.failed_stmt" => crate::migrations::failed_stmt(env, row, &key, d).await,
        "migration.concurrent_runner" => {
            crate::migrations::concurrent_runner(env, row, &key, d).await
        }
        "migration.interrupted" => crate::migrations::interrupted(env, row, &key, d).await,
        other => todo(other),
    }
}

/// Run the op and judge it with the default bound.
pub(crate) async fn plain(env: &Env, row: &Row, op: &Op, rig: &Rig) -> Result {
    let obs = rig::observe(&rig.through, op, env.bound).await;
    if let Some(p) = &rig.proxy {
        p.pass();
    }
    finish(row, op, obs, env.bound, rig, &rig.through).await
}

pub(crate) async fn finish(
    row: &Row,
    op: &Op,
    obs: Observed,
    bound: Duration,
    rig: &Rig,
    through: &Db,
) -> Result {
    let mut f = Findings::default();
    judge::check_run(&mut f, row, op, &obs, bound, rig).await;
    judge::check_after(&mut f, rig, through).await;
    done(f, format!("{} {}ms", obs.label(), obs.elapsed.as_millis()))
}
