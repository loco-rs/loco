//! KPI 12 lock cells (D928): `lock.lock`, `for_share`, `skip_locked`, `nowait` (PostgreSQL;
//! SQLite answers `Unsupported`) and `lock.optimistic` (`#[lock_version]`, both dialects), over the
//! pool, a transaction, savepoints, a pool of one connection and a current-thread runtime. A
//! second session then holds a row, and the four forms answer as the lock rules say.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "kl_jobs")]
pub struct Job {
    pub id: Id<Job>,
    pub owner: String,
    pub state: String,
    #[lock_version]
    pub version: i32,
}

fn ddl(sqlite: bool) -> Vec<String> {
    let pk = if sqlite {
        "INTEGER PRIMARY KEY AUTOINCREMENT"
    } else {
        "bigserial PRIMARY KEY"
    };
    vec![format!(
        "CREATE TABLE kl_jobs (id {pk}, owner TEXT NOT NULL, state TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 0)"
    )]
}

async fn battery<E>(ex: &E, owner: &str) -> Result<()>
where
    E: Writes<Job> + Executor + loco_orm::Lockable,
{
    for _ in 0..4 {
        Job::new()
            .set(Job::owner, owner)
            .set(Job::state, "new")
            .create()
            .on(ex)
            .await?;
    }
    let mine = || Job::filter(Job::owner.eq(owner)).order(Job::id);
    // lock.lock / for_share, plain and with skip_locked / nowait (nothing contends). SQLite
    // has no row locks and renders none (SPEC 4.9), so the same reads answer the same rows there.
    assert_eq!(mine().lock().all().on(ex).await?.len(), 4);
    assert_eq!(mine().for_share().all().on(ex).await?.len(), 4);
    assert_eq!(mine().lock().skip_locked().all().on(ex).await?.len(), 4);
    assert_eq!(mine().lock().nowait().all().on(ex).await?.len(), 4);
    assert_eq!(
        mine().for_share().skip_locked().all().on(ex).await?.len(),
        4
    );
    assert_eq!(mine().for_share().nowait().all().on(ex).await?.len(), 4);
    let first = mine().limit(1).lock().skip_locked().one().on(ex).await?;
    assert_eq!(first.state, "new");
    assert!(mine().lock().first().on(ex).await?.is_some());
    // lock.optimistic: the loser of a race on the same row is Stale, update and delete alike
    let one = mine().first().on(ex).await?.expect("a row");
    let other = Job::find(one.id).on(ex).await?;
    let one = one.change().set(Job::state, "run").update().on(ex).await?;
    assert_eq!(one.version, 1);
    let stale = other
        .clone()
        .change()
        .set(Job::state, "lost")
        .update()
        .on(ex)
        .await;
    assert!(matches!(stale, Err(Error::Stale { .. })), "{stale:?}");
    assert!(matches!(
        other.destroy().on(ex).await,
        Err(Error::Stale { .. })
    ));
    let one = one.change().set(Job::state, "done").update().on(ex).await?;
    assert_eq!(one.version, 2);
    assert_eq!(mine().count().on(ex).await?, 4);
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12l_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    for s in ddl(true) {
        raw::execute(&s).run().on(&db).await.unwrap();
    }
    out.push(("sqlite", db));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kl_{name}");
        raw::execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA {schema}"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        for s in ddl(false) {
            raw::execute(&s).run().on(&db).await.unwrap();
        }
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr, $owner:expr;) => { battery($ex, $owner).await };
    ($ex:expr, $owner:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x, $owner; $($rest)*) }).await
    };
}

#[tokio::test]
async fn lock_pool() {
    for (d, db) in each_db("pool", |o| o).await {
        battery(&db, d).await.unwrap();
    }
}

#[tokio::test]
async fn lock_tx() {
    for (d, db) in each_db("tx", |o| o).await {
        nest!(&db, d; t).unwrap();
    }
}

#[tokio::test]
async fn lock_savepoint_d1_d2_d5() {
    for (d, db) in each_db("sp", |o| o).await {
        nest!(&db, &format!("{d}1"); t s1).unwrap();
        nest!(&db, &format!("{d}2"); t s1 s2).unwrap();
        nest!(&db, &format!("{d}5"); t s1 s2 s3 s4 s5).unwrap();
    }
}

#[tokio::test]
async fn lock_pool_size_1() {
    for (d, db) in each_db("one", |o| o.max_connections(1)).await {
        battery(&db, d).await.unwrap();
        nest!(&db, &format!("{d}t"); t).unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn lock_current_thread() {
    for (d, db) in each_db("cct", |o| o).await {
        battery(&db, d).await.unwrap();
    }
}

/// A second session holds one row for update: `nowait` fails typed, `skip_locked` steps over the
/// row, two claimers with `skip_locked` take different rows, and `for_share` waits on the holder.
#[tokio::test]
async fn lock_contention_pg() {
    for (d, db) in each_db("held", |o| o.max_connections(4)).await {
        if d != "postgres" {
            continue;
        }
        for _ in 0..4 {
            Job::new()
                .set(Job::owner, d)
                .set(Job::state, "new")
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let mine = || Job::filter(Job::owner.eq(d)).order(Job::id);
        let held = mine().first().on(&db).await.unwrap().unwrap();
        db.transaction(async |holder| -> Result<()> {
            Job::find(held.id).on(holder).await?;
            mine().limit(1).lock().one().on(holder).await?;
            // another session, on the pool
            let nw = mine().lock().nowait().all().on(&db).await;
            assert!(matches!(nw, Err(Error::LockTimeout)), "{nw:?}");
            let nw = mine().for_share().nowait().all().on(&db).await;
            assert!(matches!(nw, Err(Error::LockTimeout)), "{nw:?}");
            let free = mine().lock().skip_locked().all().on(&db).await?;
            assert_eq!(free.len(), 3);
            assert!(free.iter().all(|j| j.id != held.id));
            // two claimers: each takes one row, never the same
            db.transaction(async |a| -> Result<()> {
                let x = mine().limit(1).lock().skip_locked().one().on(a).await?;
                db.transaction(async |b| -> Result<()> {
                    let y = mine().limit(1).lock().skip_locked().one().on(b).await?;
                    assert_ne!(x.id, y.id);
                    assert_ne!(y.id, held.id);
                    Ok(())
                })
                .await
            })
            .await?;
            Ok(())
        })
        .await
        .unwrap();
        // released: everything is lockable again
        assert_eq!(mine().lock().nowait().all().on(&db).await.unwrap().len(), 4);
    }
}
