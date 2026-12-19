//! `race.*` rows: several tasks of one pool contend for the same rows. Each party's errors are
//! judged like any other error (criterion 3); afterwards the kind's own invariant is checked
//! (criterion 5: exactly one winner, no lost update, every claim once, no orphan).
use std::sync::Arc;
use std::time::{Duration, Instant};

use loco_orm::error::Dialect;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};
use tokio::sync::Barrier;

use crate::judge::{self, Findings};
use crate::rig::{self, Env, Rig};
use crate::rows::Row;
use crate::scenarios::{done, Result};

#[model(table_name = "fx_docs")]
pub struct FxDoc {
    pub id: Id<FxDoc>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Unique,
    UniqueBulk,
    Fk,
    Stale,
    Lost,
    Claim,
}

pub const CLAIM_ROWS: i64 = 400;

#[derive(Default)]
pub struct Out {
    pub oks: u64,
    pub errs: Vec<Error>,
    pub ids: Vec<i64>,
}

pub fn kind(e: &str) -> Option<Kind> {
    Some(match e {
        "race.unique" => Kind::Unique,
        "race.fk" => Kind::Fk,
        "race.stale" => Kind::Stale,
        "race.lost_update" => Kind::Lost,
        "race.double_claim" => Kind::Claim,
        _ => return None,
    })
}

async fn exec(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

pub async fn setup(db: &Db, d: Dialect, k: Kind) {
    match k {
        Kind::Unique | Kind::UniqueBulk => {
            exec(db, "DROP TABLE IF EXISTS fx_race").await;
            exec(db, "CREATE TABLE fx_race (id bigint PRIMARY KEY, k bigint NOT NULL UNIQUE, who bigint NOT NULL)").await;
        }
        Kind::Fk => {
            exec(db, "DELETE FROM fx_child").await;
            exec(db, "DELETE FROM fx WHERE id = 3000").await;
            exec(db, "INSERT INTO fx (id, n, tag) VALUES (3000, 0, 'parent')").await;
        }
        Kind::Stale => {
            exec(db, "DROP TABLE IF EXISTS fx_docs").await;
            exec(db, "CREATE TABLE fx_docs (id bigint PRIMARY KEY, name text NOT NULL, lock_version integer NOT NULL DEFAULT 0)").await;
            exec(
                db,
                "INSERT INTO fx_docs (id, name, lock_version) VALUES (1, 'start', 0)",
            )
            .await;
        }
        Kind::Lost => {
            exec(db, "DROP TABLE IF EXISTS fx_ctr").await;
            exec(
                db,
                "CREATE TABLE fx_ctr (id bigint PRIMARY KEY, n bigint NOT NULL)",
            )
            .await;
            exec(db, "INSERT INTO fx_ctr (id, n) VALUES (1, 0)").await;
        }
        Kind::Claim => {
            exec(db, "DROP TABLE IF EXISTS fx_queue").await;
            exec(
                db,
                "CREATE TABLE fx_queue (id bigint PRIMARY KEY, claimed_by bigint)",
            )
            .await;
            for chunk in 0..(CLAIM_ROWS / 100) {
                let values: Vec<String> = (1..=100)
                    .map(|j| format!("({}, NULL)", chunk * 100 + j))
                    .collect();
                exec(
                    db,
                    &format!(
                        "INSERT INTO fx_queue (id, claimed_by) VALUES {}",
                        values.join(", ")
                    ),
                )
                .await;
            }
        }
    }
    let _ = d;
}

fn claim_sql(d: Dialect, who: usize) -> String {
    let lock = if d == Dialect::Postgres {
        " FOR UPDATE SKIP LOCKED"
    } else {
        ""
    };
    format!(
        "UPDATE fx_queue SET claimed_by = {who} WHERE id = (SELECT id FROM fx_queue \
         WHERE claimed_by IS NULL ORDER BY id LIMIT 1{lock}) RETURNING id"
    )
}

/// One party's work. `tx` selects the transaction variant of the row's op.
pub async fn party(k: Kind, tx: bool, d: Dialect, db: Db, i: usize, barrier: Arc<Barrier>) -> Out {
    let mut out = Out::default();
    let note = |r: std::result::Result<(), Error>, out: &mut Out| match r {
        Ok(()) => out.oks += 1,
        Err(e) => out.errs.push(e),
    };
    match k {
        Kind::Unique => {
            let id = i as i64 + 1;
            barrier.wait().await;
            if !tx {
                let r = raw::execute(&format!(
                    "INSERT INTO fx_race (id, k, who) VALUES ({id}, 1, {i})"
                ))
                .run()
                .on(&db)
                .await
                .map(|_| ());
                note(r, &mut out);
            } else {
                let r = db
                    .transaction::<_, _, Error>(async move |t| {
                        raw::execute(&format!(
                            "INSERT INTO fx_race (id, k, who) VALUES ({id}, 1, {i})"
                        ))
                        .run()
                        .on(t)
                        .await?;
                        raw::execute(&format!(
                            "INSERT INTO fx_race (id, k, who) VALUES ({}, {}, {i})",
                            id + 100,
                            1000 + id
                        ))
                        .run()
                        .on(t)
                        .await?;
                        Ok(())
                    })
                    .await;
                note(r, &mut out);
            }
        }
        Kind::UniqueBulk => {
            barrier.wait().await;
            let values: Vec<String> = (1..=5).map(|j| format!("({j}, {j}, {i})")).collect();
            let sql = format!(
                "INSERT INTO fx_race (id, k, who) VALUES {} ON CONFLICT (id) DO UPDATE SET who = excluded.who",
                values.join(", ")
            );
            let r = raw::execute(&sql).run().on(&db).await.map(|_| ());
            note(r, &mut out);
        }
        Kind::Fk => {
            barrier.wait().await;
            let r = if i.is_multiple_of(2) {
                let sql = format!(
                    "INSERT INTO fx_child (id, fx_id) VALUES ({}, 3000)",
                    100 + i
                );
                if tx {
                    db.transaction::<_, _, Error>(async move |t| {
                        raw::execute(&sql).run().on(t).await.map(|_| ())
                    })
                    .await
                } else {
                    raw::execute(&sql).run().on(&db).await.map(|_| ())
                }
            } else if tx {
                db.transaction::<_, _, Error>(async move |t| {
                    raw::execute("DELETE FROM fx WHERE id = 3000")
                        .run()
                        .on(t)
                        .await
                        .map(|_| ())
                })
                .await
            } else {
                raw::execute("DELETE FROM fx WHERE id = 3000")
                    .run()
                    .on(&db)
                    .await
                    .map(|_| ())
            };
            note(r, &mut out);
        }
        Kind::Stale => {
            let cell = FxDoc::find(Id::new(1)).on(&db).await;
            barrier.wait().await;
            match cell {
                Err(e) => out.errs.push(e),
                Ok(doc) => {
                    let name = format!("writer-{i}");
                    let r = if tx {
                        db.transaction::<_, _, Error>(async move |t| {
                            doc.change()
                                .set(FxDoc::name, name)
                                .update()
                                .on(t)
                                .await
                                .map(|_| ())
                        })
                        .await
                    } else {
                        doc.change()
                            .set(FxDoc::name, name)
                            .update()
                            .on(&db)
                            .await
                            .map(|_| ())
                    };
                    note(r, &mut out);
                }
            }
        }
        Kind::Lost => {
            barrier.wait().await;
            let rounds = if tx { 25 } else { 100 };
            for _ in 0..rounds {
                let r = if tx {
                    db.transaction::<_, _, Error>(async move |t| {
                        let lock = if d == Dialect::Postgres {
                            " FOR UPDATE"
                        } else {
                            ""
                        };
                        let v = raw::query::<(i64,)>(&format!(
                            "SELECT n FROM fx_ctr WHERE id = 1{lock}"
                        ))
                        .one()
                        .on(t)
                        .await?
                        .0;
                        raw::execute(&format!("UPDATE fx_ctr SET n = {} WHERE id = 1", v + 1))
                            .run()
                            .on(t)
                            .await?;
                        Ok(())
                    })
                    .await
                } else {
                    raw::execute("UPDATE fx_ctr SET n = n + 1 WHERE id = 1")
                        .run()
                        .on(&db)
                        .await
                        .map(|_| ())
                };
                note(r, &mut out);
            }
        }
        Kind::Claim => {
            barrier.wait().await;
            let mut attempts = 0;
            loop {
                let sql = claim_sql(d, i);
                let r: std::result::Result<Option<(i64,)>, Error> = if tx {
                    db.transaction::<_, _, Error>(async move |t| {
                        raw::query::<(i64,)>(&sql).first().on(t).await
                    })
                    .await
                } else {
                    raw::query::<(i64,)>(&sql).first().on(&db).await
                };
                match r {
                    Ok(Some((id,))) => {
                        out.ids.push(id);
                        out.oks += 1;
                    }
                    Ok(None) => {
                        // The queue looked empty to this claimer: stop only if it is.
                        let left = raw::query::<(i64,)>(
                            "SELECT count(*) FROM fx_queue WHERE claimed_by IS NULL",
                        )
                        .one()
                        .on(&db)
                        .await
                        .map_or(1, |r| r.0);
                        if left == 0 {
                            break;
                        }
                        attempts += 1;
                    }
                    Err(e) => {
                        let retry = e.is_retryable();
                        out.errs.push(e);
                        attempts += 1;
                        if !retry {
                            break;
                        }
                    }
                }
                if attempts > 400 {
                    break;
                }
            }
        }
    }
    out
}

/// The kind's invariant over all parties' results; each string is a violation.
pub async fn verify(k: Kind, tx: bool, db: &Db, outs: &[Out]) -> Vec<String> {
    let oks: u64 = outs.iter().map(|o| o.oks).sum();
    let one = |sql: &'static str| async move {
        raw::query::<(i64,)>(sql)
            .one()
            .on(db)
            .await
            .map(|r| r.0)
            .unwrap_or(-1)
    };
    let mut v = Vec::new();
    match k {
        Kind::Unique => {
            let rows = one("SELECT count(*) FROM fx_race WHERE k = 1").await;
            if oks != 1 || rows != 1 {
                v.push(format!(
                    "5: {oks} task(s) succeeded and {rows} row(s) hold the key; exactly one must"
                ));
            }
            if tx {
                let side = one("SELECT count(*) FROM fx_race WHERE k >= 1000").await;
                if side != oks as i64 {
                    v.push(format!(
                        "5: {side} second-statement row(s) for {oks} committed transaction(s)"
                    ));
                }
            }
        }
        Kind::UniqueBulk => {
            let rows = one("SELECT count(*) FROM fx_race").await;
            if rows != 5 {
                v.push(format!(
                    "5: {rows} row(s) after concurrent upserts of 5 keys; exactly 5 must remain"
                ));
            }
        }
        Kind::Fk => {
            let orphans = one("SELECT count(*) FROM fx_child c WHERE NOT EXISTS (SELECT 1 FROM fx p WHERE p.id = c.fx_id)").await;
            if orphans != 0 {
                v.push(format!("5: {orphans} orphan child row(s)"));
            }
        }
        Kind::Stale => {
            let ver = one("SELECT lock_version FROM fx_docs WHERE id = 1").await;
            if oks != 1 || ver != 1 {
                v.push(format!("5: {oks} update(s) succeeded, lock_version is {ver}; exactly one update must land"));
            }
            for o in outs {
                for e in &o.errs {
                    if e.label() != "stale" {
                        v.push(format!("5: a loser got {} instead of stale", e.label()));
                    }
                }
            }
        }
        Kind::Lost => {
            let n = one("SELECT n FROM fx_ctr WHERE id = 1").await;
            if n != oks as i64 {
                v.push(format!(
                    "5: counter is {n} after {oks} successful increment(s): lost updates"
                ));
            }
        }
        Kind::Claim => {
            let mut ids: Vec<i64> = outs.iter().flat_map(|o| o.ids.clone()).collect();
            let total = ids.len() as i64;
            ids.sort_unstable();
            ids.dedup();
            let unclaimed = one("SELECT count(*) FROM fx_queue WHERE claimed_by IS NULL").await;
            if ids.len() as i64 != total || total != CLAIM_ROWS || unclaimed != 0 {
                v.push(format!(
                    "5: {total} claim(s) over {} distinct row(s) of {CLAIM_ROWS}, {unclaimed} unclaimed",
                    ids.len()
                ));
            }
        }
    }
    v
}

pub struct Run {
    pub oks: u64,
    pub errors: Vec<Error>,
    pub violations: Vec<String>,
    pub panics: Vec<String>,
    pub hang: bool,
    pub elapsed: Duration,
}

/// Run `n` parties (each `(kind, party index)`) against one rig, all kinds set up first.
pub async fn run_parties(rig: &Rig, parties: &[(Kind, bool)], jitter: &[u64]) -> Run {
    let d = rig.dialect;
    let n = parties.len();
    let mut opts = ConnectOptions::new(&rig.url)
        .max_connections(n.max(2) as u32)
        .acquire_timeout(Duration::from_secs(20));
    if d == Dialect::Postgres {
        opts = opts.client_timeout(Duration::from_secs(10));
    }
    let db = Db::connect_with(opts).await.unwrap();
    let mut kinds: Vec<Kind> = parties.iter().map(|p| p.0).collect();
    kinds.sort_by_key(|k| *k as u8);
    kinds.dedup();
    for k in &kinds {
        setup(&rig.direct, d, *k).await;
    }
    let started = Instant::now();
    let barrier = Arc::new(Barrier::new(n));
    let mut tasks = Vec::new();
    for (i, (k, tx)) in parties.iter().enumerate() {
        let (db, b, k, tx, wait) = (
            db.clone(),
            barrier.clone(),
            *k,
            *tx,
            jitter.get(i).copied().unwrap_or(0),
        );
        tasks.push(tokio::spawn(async move {
            tokio::time::sleep(Duration::from_micros(wait)).await;
            party(k, tx, d, db, i, b).await
        }));
    }
    let mut run = Run {
        oks: 0,
        errors: vec![],
        violations: vec![],
        panics: vec![],
        hang: false,
        elapsed: Duration::ZERO,
    };
    let mut outs: Vec<Vec<Out>> = kinds.iter().map(|_| Vec::new()).collect();
    for (i, t) in tasks.into_iter().enumerate() {
        match tokio::time::timeout(Duration::from_secs(40), t).await {
            Err(_) => run.hang = true,
            Ok(Err(e)) => run.panics.push(e.to_string()),
            Ok(Ok(o)) => {
                let slot = kinds.iter().position(|k| *k == parties[i].0).unwrap();
                run.oks += o.oks;
                outs[slot].push(o);
            }
        }
    }
    run.elapsed = started.elapsed();
    if !run.hang {
        for (slot, k) in kinds.iter().enumerate() {
            let tx = parties.iter().any(|p| p.0 == *k && p.1);
            run.violations
                .extend(verify(*k, tx, &rig.direct, &outs[slot]).await);
        }
    }
    for o in outs.into_iter().flatten() {
        run.errors.extend(o.errs);
    }
    db.close().await;
    run
}

/// Judge a run against the row: criteria 1, 2, 3 per error, 5 per violation.
pub fn judge_run(f: &mut Findings, row: &Row, run: &Run) {
    for p in &run.panics {
        f.fail(format!("1: panic: {p}"));
    }
    if run.hang {
        f.fail("2: a party did not end within 40 s");
    }
    for e in &run.errors {
        judge::check_error(f, row, e);
    }
    for v in &run.violations {
        f.fail(v.clone());
    }
}

pub async fn scenario(env: &Env, row: &Row, key: &str, d: Dialect, k: Kind) -> Result {
    let tx = row.op == "transaction";
    let k = if k == Kind::Unique && row.op == "bulk_write" {
        Kind::UniqueBulk
    } else {
        k
    };
    let mut f = Findings::default();
    let mut shown = Vec::new();
    for n in [2usize, 8] {
        let rig = rig::open(env, &format!("{key}{n}"), d, |o| o).await;
        let parties: Vec<(Kind, bool)> = (0..n).map(|_| (k, tx)).collect();
        let run = run_parties(&rig, &parties, &[]).await;
        judge_run(&mut f, row, &run);
        judge::check_after(&mut f, &rig, &rig.through).await;
        shown.push(format!(
            "n={n} ok={} err={} {}ms",
            run.oks,
            run.errors.len(),
            run.elapsed.as_millis()
        ));
        rig.through.close().await;
        rig.direct.close().await;
    }
    done(f, shown.join(" "))
}
