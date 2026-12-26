//! SQLite lock faults: `sqlite.busy` (a peer holds the write lock past busy_timeout) and
//! `sqlite.busy_snapshot` (a deferred transaction that read tries to write after a peer committed).
use std::sync::Arc;

use loco_orm::error::Dialect;
use loco_orm::prelude::*;
use loco_orm::raw;
use tokio::sync::Notify;

use crate::ops::{Kind, Op};
use crate::rig::{self, Env};
use crate::rows::Row;
use crate::scenarios::{finish, warm, Result};

pub async fn busy(env: &Env, row: &Row, key: &str, op: Op) -> Result {
    let rig = rig::open(env, key, Dialect::Sqlite, |o| {
        o.pragma("busy_timeout", "200")
    })
    .await;
    warm(&rig.through).await;
    let blocker = rig.direct.begin().await.unwrap();
    raw::execute("UPDATE fx SET n = n WHERE id = 1")
        .run()
        .on(&blocker)
        .await
        .unwrap();
    let obs = rig::observe(&rig.through, &op, env.bound).await;
    blocker.rollback().await.unwrap();
    finish(row, &op, obs, env.bound, &rig, &rig.through).await
}

/// WAL; the op's transaction reads first, a peer commits a write, then the op's statements run.
pub async fn busy_snapshot(env: &Env, row: &Row, key: &str, op: Op) -> Result {
    let rig = rig::open(env, key, Dialect::Sqlite, |o| {
        o.pragma("busy_timeout", "200")
    })
    .await;
    let mode = raw::query::<(String,)>("PRAGMA journal_mode = WAL")
        .one()
        .on(&rig.direct)
        .await
        .unwrap();
    assert_eq!(mode.0, "wal", "the fixture database must switch to WAL");
    warm(&rig.through).await;
    let reached = Arc::new(Notify::new());
    let resume = Arc::new(Notify::new());
    let (db, stmts, kind) = (rig.through.clone(), op.stmts.clone(), op.kind);
    let (r2, s2) = (reached.clone(), resume.clone());
    let started = std::time::Instant::now();
    let task = tokio::spawn(async move {
        db.transaction::<_, _, Error>(async move |tx| {
            raw::query::<(i64,)>("SELECT count(*) FROM fx")
                .one()
                .on(tx)
                .await?;
            r2.notify_one();
            s2.notified().await;
            if kind == Kind::Savepoint {
                raw::execute(&stmts[0]).run().on(tx).await?;
                let sp = tx.savepoint("sp").await?;
                raw::execute(&stmts[1]).run().on(tx).await?;
                sp.release().await?;
                raw::execute(&stmts[2]).run().on(tx).await?;
            } else {
                for s in &stmts {
                    raw::execute(s).run().on(tx).await?;
                }
            }
            Ok(())
        })
        .await
    });
    reached.notified().await;
    // If transactions begin IMMEDIATE the peer cannot commit meanwhile: no snapshot conflict can
    // arise and the op must succeed.
    let peer = Db::connect_with(
        loco_orm::ConnectOptions::new(&rig.url)
            .max_connections(1)
            .pragma("busy_timeout", "100"),
    )
    .await
    .unwrap();
    raw::execute("UPDATE fx SET n = n + 1 WHERE id = 2")
        .run()
        .on(&peer)
        .await
        .ok();
    peer.close().await;
    resume.notify_one();
    let outcome = match tokio::time::timeout(env.bound, task).await {
        Err(_) => rig::Outcome::Hang,
        Ok(Err(e)) => rig::Outcome::Panic(e.to_string()),
        Ok(Ok(Ok(()))) => rig::Outcome::Ok(0),
        Ok(Ok(Err(e))) => rig::Outcome::Err(e),
    };
    let obs = rig::Observed {
        outcome,
        elapsed: started.elapsed(),
    };
    finish(row, &op, obs, env.bound, &rig, &rig.through).await
}
