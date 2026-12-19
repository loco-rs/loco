//! Server-side faults: statement and lock timeouts, deadlock, serialization failure, a read-only
//! executor, a schema changed under the statement cache. The second party is a plain connection
//! on the database itself; the unit under test is always `rig.through`.
use std::time::Duration;

use loco_orm::error::Dialect;
use loco_orm::exec::SessionValue;
use loco_orm::raw;

use crate::ops::{self, Kind, Op};
use crate::rig::{self, Env};
use crate::rows::Row;
use crate::scenarios::{done, finish, plain, warm, Result};

fn marker(i: usize) -> String {
    format!("/*S{i}*/")
}

/// Make the op's work take a second on the server: every read row, or the last write.
fn slow(op: &mut Op) {
    if op.kind == Kind::Read {
        for s in &mut op.stmts {
            let at = s.find(" ORDER BY").or_else(|| s.find(" /*S")).unwrap();
            s.insert_str(at, " AND pg_sleep(1) IS NOT NULL");
        }
        return;
    }
    let i = op.stmts.len() - 1;
    op.stmts[i] = match (op.table, op.ids.last()) {
        (Some(t), _) => format!(
            "INSERT INTO {t} SELECT 1 FROM (SELECT pg_sleep(1)) s {}",
            marker(i)
        ),
        (None, Some(id)) => format!(
            "INSERT INTO fx (id, n, tag) SELECT {id}, 1, 'op' FROM (SELECT pg_sleep(1)) s {}",
            marker(i)
        ),
        _ => unreachable!(),
    };
}

pub async fn stmt_timeout(env: &Env, row: &Row, key: &str, mut op: Op) -> Result {
    slow(&mut op);
    let rig = rig::open(env, key, Dialect::Postgres, |o| {
        o.statement_timeout(Some(Duration::from_millis(300)))
    })
    .await;
    warm(&rig.through).await;
    plain(env, row, &op, &rig).await
}

pub async fn lock_timeout(env: &Env, row: &Row, key: &str, mut op: Op) -> Result {
    if op.table.is_some() {
        // A migration meets a lock with DDL on a table somebody holds.
        let i = op.stmts.len() - 1;
        op.stmts[i] = format!("ALTER TABLE fx ADD COLUMN lt_col int {}", marker(i));
    }
    let rig = rig::open(env, key, Dialect::Postgres, |o| {
        o.lock_timeout(Some(Duration::from_millis(300)))
    })
    .await;
    warm(&rig.through).await;
    let blocker = rig.direct.begin().await.unwrap();
    raw::execute("LOCK TABLE fx IN ACCESS EXCLUSIVE MODE")
        .run()
        .on(&blocker)
        .await
        .unwrap();
    let obs = rig::observe(&rig.through, &op, env.bound).await;
    blocker.rollback().await.unwrap();
    finish(row, &op, obs, env.bound, &rig, &rig.through).await
}

/// The op takes row 2 then row 1; a second transaction holds row 1 and, once the op waits for
/// it, asks for row 2. The op started waiting first, so it is the one the server aborts.
pub async fn deadlock(env: &Env, row: &Row, key: &str, mut op: Op) -> Result {
    let lock2 = "SELECT id FROM fx WHERE id = 2 FOR UPDATE";
    let lock1 = "SELECT id FROM fx WHERE id = 1 FOR UPDATE";
    match op.kind {
        Kind::Write => {
            let rows = op
                .ids
                .iter()
                .map(|id| format!("({id}, 1, 'op')"))
                .collect::<Vec<_>>()
                .join(", ");
            op.stmts[0] = format!(
                "WITH ins AS (INSERT INTO fx (id, n, tag) VALUES {rows} RETURNING id) \
                 SELECT ({lock2}), ({lock1}), (SELECT count(*) FROM ins) {}",
                marker(0)
            );
        }
        _ => {
            op.stmts.truncate(1);
            op.stmts.push(format!("{lock2} {}", marker(1)));
            op.stmts.push(format!("{lock1} {}", marker(2)));
        }
    }
    let rig = rig::open(env, key, Dialect::Postgres, |o| o).await;
    warm(&rig.through).await;
    let (ready_tx, ready) = tokio::sync::oneshot::channel();
    let direct = rig.direct.clone();
    let party = tokio::spawn(async move {
        let b = direct.begin().await.unwrap();
        raw::execute("UPDATE fx SET n = n WHERE id = 1")
            .run()
            .on(&b)
            .await
            .unwrap();
        ready_tx.send(()).ok();
        tokio::time::sleep(Duration::from_millis(400)).await;
        let r = raw::execute("UPDATE fx SET n = n WHERE id = 2")
            .run()
            .on(&b)
            .await;
        if r.is_ok() {
            b.commit().await.is_ok()
        } else {
            false
        }
    });
    ready.await.ok();
    let obs = rig::observe(&rig.through, &op, env.bound).await;
    let other = party.await.unwrap_or(false);
    let mut r = finish(row, &op, obs, env.bound, &rig, &rig.through).await;
    if !other {
        r.findings
            .fail("3: the other party of the deadlock did not complete");
    }
    r
}

/// Repeatable read: the op reads, a second connection changes row 1 and commits, the op then
/// updates row 1 and the server refuses (40001).
pub async fn serialization(env: &Env, row: &Row, key: &str, mut op: Op) -> Result {
    op.stmts.truncate(1);
    op.stmts.push(format!("SELECT pg_sleep(0.8) {}", marker(1)));
    op.stmts.push(format!(
        "UPDATE fx SET n = n + 1 WHERE id = 1 {}",
        marker(2)
    ));
    let rig = rig::open(env, key, Dialect::Postgres, |o| {
        o.session_variable(
            "default_transaction_isolation",
            SessionValue::Text("repeatable read".into()),
        )
    })
    .await;
    warm(&rig.through).await;
    let direct = rig.direct.clone();
    let party = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        raw::execute("UPDATE fx SET n = n + 10 WHERE id = 1")
            .run()
            .on(&direct)
            .await
            .is_ok()
    });
    let obs = rig::observe(&rig.through, &op, env.bound).await;
    let other = party.await.unwrap_or(false);
    let mut r = finish(row, &op, obs, env.bound, &rig, &rig.through).await;
    if !other {
        r.findings.fail("3: the concurrent writer failed");
    }
    r
}

pub async fn read_only_write(env: &Env, row: &Row, key: &str, d: Dialect, op: Op) -> Result {
    // `read_only` is SQLite's; on PostgreSQL the session is made read-only on the server.
    let rig = rig::open(env, key, d, |o| {
        if d == Dialect::Postgres {
            o.session_variable("default_transaction_read_only", SessionValue::On)
        } else {
            o.read_only(true)
        }
    })
    .await;
    plain(env, row, &op, &rig).await
}

/// Run the op once so the statement cache holds it, change the schema from another
/// connection, run it again: an added column must not matter; a changed one is a success after a
/// re-prepare or a typed error, never a wrong decode.
pub async fn schema_changed(env: &Env, row: &Row, key: &str, d: Dialect, op: Op) -> Result {
    let rig = rig::open(env, key, d, |o| o).await;
    let first = rig::observe(&rig.through, &op, env.bound).await;
    ops::clean(&rig.direct, &op).await;
    let mut extra = Vec::new();
    if !matches!(first.outcome, rig::Outcome::Ok(_)) {
        extra.push(format!(
            "3: the first run (nothing changed) failed: {}",
            first.label()
        ));
    }
    // (a) an added column.
    raw::execute("ALTER TABLE fx ADD COLUMN extra_col int")
        .run()
        .on(&rig.direct)
        .await
        .unwrap();
    let a = rig::observe(&rig.through, &op, env.bound).await;
    if !matches!(a.outcome, rig::Outcome::Ok(_)) {
        extra.push(format!(
            "3: after an added column the op failed: {}",
            a.label()
        ));
    }
    ops::clean(&rig.direct, &op).await;
    // (b) a column the statements use is changed.
    let (change, undo) = if d == Dialect::Postgres {
        (
            "ALTER TABLE fx ALTER COLUMN n TYPE numeric USING n::numeric",
            "ALTER TABLE fx ALTER COLUMN n TYPE bigint USING n::bigint",
        )
    } else {
        (
            "ALTER TABLE fx RENAME COLUMN n TO n_moved",
            "ALTER TABLE fx RENAME COLUMN n_moved TO n",
        )
    };
    raw::execute(change).run().on(&rig.direct).await.unwrap();
    let obs = rig::observe(&rig.through, &op, env.bound).await;
    raw::execute(undo).run().on(&rig.direct).await.unwrap();
    let mut r = finish(row, &op, obs, env.bound, &rig, &rig.through).await;
    for m in extra {
        r.findings.fail(m);
    }
    done(r.findings, r.observed)
}
