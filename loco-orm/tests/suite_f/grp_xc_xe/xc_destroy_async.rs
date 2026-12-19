//! Deferred audit XC (D1859d): `dependent = destroy_async` (Rails `DestroyAssociationAsyncJob`). The
//! children are destroyed after the owner's transaction commits, by a job the pool's `AsyncDestroyer`
//! takes; a rolled back owner enqueues nothing; with no destroyer the job runs at once after the commit.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, AsyncDestroyer, ConnectOptions, DestroyJob};

#[model(table_name = "xc_da_yards")]
#[has_many(pegs: Peg, foreign_key = yard_id, dependent = destroy_async)]
pub struct Yard {
    pub id: Id<Yard>,
    pub name: String,
}

#[model(table_name = "xc_da_pegs")]
pub struct Peg {
    pub id: Id<Peg>,
    pub yard_id: Option<Id<Yard>>,
}

const fn never(_: &Keep) -> bool {
    false
}

const fn always(_: &Allow) -> bool {
    true
}

/// `ensuring_owner_was`: the job leaves the children alone while the owner exists and the answer is false.
#[model(table_name = "xc_da_yards")]
#[has_many(pegs: Peg, foreign_key = yard_id, dependent = destroy_async, ensuring_owner_was = never)]
pub struct Keep {
    pub id: Id<Keep>,
    pub name: String,
}

/// The same, with an answer of true.
#[model(table_name = "xc_da_yards")]
#[has_many(pegs: Peg, foreign_key = yard_id, dependent = destroy_async, ensuring_owner_was = always)]
pub struct Allow {
    pub id: Id<Allow>,
    pub name: String,
}

/// The app's queue: keeps the jobs until a worker runs them.
#[derive(Default)]
struct Queue(Mutex<Vec<DestroyJob>>);

impl AsyncDestroyer for Queue {
    fn enqueue(&self, job: DestroyJob) -> Result<()> {
        self.0.lock().unwrap().push(job);
        Ok(())
    }
}

async fn setup(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
}

async fn yard_with_pegs(db: &Db, name: &str, n: usize) -> Yard {
    let y = Yard::new()
        .set(Yard::name, name)
        .create()
        .on(db)
        .await
        .unwrap();
    for _ in 0..n {
        Peg::new()
            .set(Peg::yard_id, y.id)
            .create()
            .on(db)
            .await
            .unwrap();
    }
    y
}

async fn run(url: &str, ddl: &[&str]) {
    let plain = Db::connect(url).await.unwrap();
    setup(&plain, ddl).await;

    // No destroyer registered: the job runs in process right after the commit.
    let y = yard_with_pegs(&plain, "inline", 2).await;
    y.destroy().on(&plain).await.unwrap();
    assert_eq!(Peg::query().count().on(&plain).await.unwrap(), 0);

    // A registered queue takes the job; the children stay until a worker runs it.
    let queue = Arc::new(Queue::default());
    let db = Db::connect_with(ConnectOptions::new(url).async_destroyer(queue.clone()))
        .await
        .unwrap();
    let y = yard_with_pegs(&db, "queued", 3).await;
    y.destroy().on(&db).await.unwrap();
    assert!(!Yard::filter(Yard::name.eq("queued"))
        .exists()
        .on(&db)
        .await
        .unwrap());
    assert_eq!(
        Peg::query().count().on(&db).await.unwrap(),
        3,
        "children wait for the worker"
    );
    let jobs = std::mem::take(&mut *queue.0.lock().unwrap());
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        (jobs[0].model(), jobs[0].table(), jobs[0].ids().len()),
        ("Peg", "xc_da_pegs", 3)
    );
    for job in jobs {
        assert_eq!(job.run(&db).await.unwrap(), 3);
    }
    assert_eq!(Peg::query().count().on(&db).await.unwrap(), 0);

    // A rolled back owner enqueues nothing and keeps its children.
    let y = yard_with_pegs(&db, "rolled", 2).await;
    let out: Result<()> = db
        .transaction(async |tx| {
            y.clone().destroy().on(tx).await?;
            Err(Error::Configuration("rollback".into()))
        })
        .await;
    assert!(out.is_err());
    assert!(queue.0.lock().unwrap().is_empty());
    assert_eq!(Peg::query().count().on(&db).await.unwrap(), 2);

    // `ensuring_owner_was`: an owner that is gone lets the job destroy the children; one that is back
    // (here, recreated under its key) is asked first, and a false answer keeps them.
    for (answer, expected) in [(false, 0), (true, 2)] {
        let (id, name) = if answer {
            let owner = Allow::new()
                .set(Allow::name, "allow")
                .create()
                .on(&db)
                .await
                .unwrap();
            for _ in 0..2 {
                Peg::new()
                    .set(Peg::yard_id, Id::new(*owner.id.get()))
                    .create()
                    .on(&db)
                    .await
                    .unwrap();
            }
            let id = *owner.id.get();
            owner.destroy().on(&db).await.unwrap();
            (id, "allow")
        } else {
            let owner = Keep::new()
                .set(Keep::name, "keep")
                .create()
                .on(&db)
                .await
                .unwrap();
            for _ in 0..2 {
                Peg::new()
                    .set(Peg::yard_id, Id::new(*owner.id.get()))
                    .create()
                    .on(&db)
                    .await
                    .unwrap();
            }
            let id = *owner.id.get();
            owner.destroy().on(&db).await.unwrap();
            (id, "keep")
        };
        let jobs = std::mem::take(&mut *queue.0.lock().unwrap());
        assert_eq!(jobs.len(), 1);
        // Put the owner back, as a record the job finds.
        raw::execute(&format!(
            "INSERT INTO xc_da_yards (id, name) VALUES ({id}, '{name}')"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        for job in jobs {
            assert_eq!(job.run(&db).await.unwrap(), expected, "{name}");
        }
        raw::execute(&format!("DELETE FROM xc_da_pegs WHERE yard_id = {id}"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    // One committed transaction, one job per destroyed owner, queued after the commit.
    db.transaction(async |tx| {
        y.destroy().on(tx).await?;
        assert!(
            queue.0.lock().unwrap().is_empty(),
            "nothing is queued before the commit"
        );
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    assert_eq!(queue.0.lock().unwrap().len(), 1);
    // An owner with no children enqueues nothing.
    let lonely = yard_with_pegs(&db, "lonely", 0).await;
    lonely.destroy().on(&db).await.unwrap();
    assert_eq!(queue.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn sqlite_destroy_async() {
    let dir = scratch::path(format!("xc_da_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/da.sqlite3?mode=rwc", dir.display());
    run(
        &url,
        &[
            "CREATE TABLE xc_da_yards (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xc_da_pegs (id INTEGER PRIMARY KEY AUTOINCREMENT, yard_id INTEGER)",
        ],
    )
    .await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postgres_destroy_async() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    run(
        &url,
        &[
            "DROP TABLE IF EXISTS xc_da_pegs, xc_da_yards",
            "CREATE TABLE xc_da_yards (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xc_da_pegs (id bigserial PRIMARY KEY, yard_id bigint)",
        ],
    )
    .await;
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE xc_da_pegs, xc_da_yards")
        .run()
        .on(&db)
        .await
        .unwrap();
}
