//! The eight operation classes as scripts of statements. Each statement carries a marker
//! comment `/*S<i>*/` so the proxy can cut at statement i, and each op knows its footprint: the
//! rows (or table) that tell "fully happened" from "did not happen".
use loco_orm::prelude::*;
use loco_orm::raw;

use crate::fixture::SEED_ROWS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Read,
    Write,
    Tx,
    Savepoint,
}

#[derive(Clone, Debug)]
pub struct Op {
    pub name: &'static str,
    pub kind: Kind,
    pub stmts: Vec<String>,
    /// Ids the op inserts into `fx` (all or none).
    pub ids: Vec<i64>,
    /// A table the op creates (migration).
    pub table: Option<&'static str>,
    /// Rows a read must return (when it succeeds).
    pub expect_rows: usize,
}

/// `bulk_write` as the rows with an autocommit outcome mean it: one multi-row `INSERT`, so that
/// "either" is all rows or none.
pub fn bulk_single() -> Op {
    Op {
        name: "bulk_write",
        kind: Kind::Write,
        stmts: vec![format!(
            "INSERT INTO fx (id, n, tag) VALUES (20001, 1, 'op'), (20002, 1, 'op'), (20003, 1, 'op') {}",
            m(0)
        )],
        ids: vec![20_001, 20_002, 20_003],
        table: None,
        expect_rows: 0,
    }
}

fn m(i: usize) -> String {
    format!("/*S{i}*/")
}

/// The operation `name`; `violation` replaces the last statement with one that must fail.
pub fn op(name: &str, violation: Option<&str>) -> Op {
    let ins = |id: i64, i: usize| {
        format!(
            "INSERT INTO fx (id, n, tag) VALUES ({id}, 1, 'op') {}",
            m(i)
        )
    };
    let mut o = match name {
        "single_read" => Op {
            name: "single_read",
            kind: Kind::Read,
            stmts: vec![format!("SELECT n FROM fx WHERE id = 1 {}", m(0))],
            ids: vec![],
            table: None,
            expect_rows: 1,
        },
        "streamed_read" => Op {
            name: "streamed_read",
            kind: Kind::Read,
            stmts: vec![format!(
                "SELECT id FROM fx WHERE id <= {SEED_ROWS} ORDER BY id {}",
                m(0)
            )],
            ids: vec![],
            table: None,
            expect_rows: SEED_ROWS as usize,
        },
        "preload" => Op {
            name: "preload",
            kind: Kind::Read,
            stmts: vec![
                format!("SELECT id FROM fx WHERE id IN (1, 2) ORDER BY id {}", m(0)),
                format!(
                    "SELECT id FROM fx_child WHERE fx_id IN (1, 2) ORDER BY id {}",
                    m(1)
                ),
            ],
            ids: vec![],
            table: None,
            expect_rows: 2,
        },
        "single_write" => Op {
            name: "single_write",
            kind: Kind::Write,
            stmts: vec![ins(10_001, 0)],
            ids: vec![10_001],
            table: None,
            expect_rows: 0,
        },
        "bulk_write" => Op {
            name: "bulk_write",
            kind: Kind::Tx,
            stmts: vec![ins(20_001, 0), ins(20_002, 1), ins(20_003, 2)],
            ids: vec![20_001, 20_002, 20_003],
            table: None,
            expect_rows: 0,
        },
        "transaction" => Op {
            name: "transaction",
            kind: Kind::Tx,
            stmts: vec![ins(30_001, 0), ins(30_002, 1)],
            ids: vec![30_001, 30_002],
            table: None,
            expect_rows: 0,
        },
        "savepoint" => Op {
            name: "savepoint",
            kind: Kind::Savepoint,
            stmts: vec![ins(40_001, 0), ins(40_002, 1), ins(40_003, 2)],
            ids: vec![40_001, 40_002, 40_003],
            table: None,
            expect_rows: 0,
        },
        "migration" => Op {
            name: "migration",
            kind: Kind::Tx,
            stmts: vec![
                format!("CREATE TABLE fx_mig (id bigint PRIMARY KEY) {}", m(0)),
                format!("INSERT INTO fx_mig VALUES (1) {}", m(1)),
            ],
            ids: vec![],
            table: Some("fx_mig"),
            expect_rows: 0,
        },
        other => panic!("unknown op {other}"),
    };
    if let Some(v) = violation {
        let i = o.stmts.len() - 1;
        let id = *o.ids.last().unwrap_or(&0);
        let bad = match v {
            "unique" => format!("INSERT INTO fx (id, n, tag) VALUES (1, 1, 'dup') {}", m(i)),
            "fk" => format!(
                "INSERT INTO fx_child (id, fx_id) VALUES (900{i}, 999999) {}",
                m(i)
            ),
            "not_null" => format!(
                "INSERT INTO fx (id, n, tag) VALUES ({}, NULL, 'nn') {}",
                id.max(1) + 5000,
                m(i)
            ),
            "check" => format!(
                "INSERT INTO fx (id, n, tag) VALUES ({}, -1, 'ck') {}",
                id.max(1) + 5000,
                m(i)
            ),
            "exclusion" => format!(
                "INSERT INTO fx_ex (id, n) VALUES ({}, 7) {}",
                id.max(1) + 5000,
                m(i)
            ),
            other => panic!("unknown violation {other}"),
        };
        if o.table.is_some() {
            // A migration fails on its own last statement; keep the DDL first.
            *o.stmts.last_mut().unwrap() = bad.replace("900", "950");
        } else {
            o.stmts[i] = bad;
            o.ids.pop();
        }
    }
    o
}

/// Run the op against `db` as the application would.
pub async fn run(db: &Db, op: &Op) -> Result<usize, Error> {
    match op.kind {
        Kind::Read => {
            let mut rows = 0;
            for s in &op.stmts {
                rows = raw::query::<(i64,)>(s).all(db).await?.len();
            }
            Ok(rows)
        }
        Kind::Write => {
            let mut rows = 0;
            for s in &op.stmts {
                if s.contains("RETURNING") {
                    rows = raw::query::<(i64,)>(s).all(db).await?.len();
                } else {
                    raw::execute(s).run(db).await?;
                }
            }
            Ok(rows)
        }
        Kind::Tx => {
            let stmts = op.stmts.clone();
            db.transaction::<_, _, Error>(async move |tx| {
                for s in &stmts {
                    let t = std::time::Instant::now();
                    let r = raw::execute(s).run(tx).await;
                    if std::env::var_os("FAULT_TRACE").is_some() {
                        eprintln!(
                            "  trace: {s} -> {:?} after {:?}",
                            r.as_ref().map(|_| ()).map_err(|e| e.label()),
                            t.elapsed()
                        );
                    }
                    r?;
                }
                Ok(())
            })
            .await?;
            Ok(0)
        }
        Kind::Savepoint => {
            let stmts = op.stmts.clone();
            db.transaction::<_, _, Error>(async move |tx| {
                raw::execute(&stmts[0]).run(tx).await?;
                let sp = tx.savepoint("sp").await?;
                raw::execute(&stmts[1]).run(tx).await?;
                sp.release().await?;
                raw::execute(&stmts[2]).run(tx).await?;
                Ok(())
            })
            .await?;
            Ok(0)
        }
    }
}

/// How much of the op's footprint is present in the database: (present, total).
pub async fn footprint(db: &Db, op: &Op) -> (usize, usize) {
    if let Some(t) = op.table {
        let n = raw::query::<(i64,)>(&format!("SELECT count(*) FROM {t}"))
            .one(db)
            .await
            .map_or(0, |r| r.0 as usize);
        return (n, 1);
    }
    if op.ids.is_empty() {
        return (0, 0);
    }
    let list = op
        .ids
        .iter()
        .map(i64::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    let n = raw::query::<(i64,)>(&format!("SELECT count(*) FROM fx WHERE id IN ({list})"))
        .one(db)
        .await
        .unwrap()
        .0 as usize;
    (n, op.ids.len())
}

/// Remove what the op may have left, so the same op can run again.
pub async fn clean(db: &Db, op: &Op) {
    if let Some(t) = op.table {
        let _ = raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run(db)
            .await;
    }
    for id in &op.ids {
        let _ = raw::execute(&format!("DELETE FROM fx WHERE id = {id}"))
            .run(db)
            .await;
    }
}
