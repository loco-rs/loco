//! A named savepoint rolled back to is invisible to the transaction manager (unit XE, D1836), as Rails'
//! `create_savepoint` / `rollback_to_savepoint`: the rows are undone, a record written inside still gets `after_commit`
//! when the transaction commits and no `after_rollback`; a block opened with `transaction(..)` does track its writes.
//! Records of one class and id are folded into one commit (Rails `prepare_instances_to_run_callbacks_on`), and SQLite hands
//! a rolled-back row's id to the next insert while PostgreSQL does not, so the commits differ per dialect (corpus
//! `workflow.16` diffs both against `ActiveRecord`). SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[model(table_name = "xe_rs_items", callbacks)]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

impl Callbacks for Item {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_commit(|row, _| LOG.lock().unwrap().push(format!("commit:{}", row.name)))
            .after_rollback(|row, _| LOG.lock().unwrap().push(format!("rollback:{}", row.name)));
    }
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE xe_rs_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS xe_rs_items",
    "CREATE TABLE xe_rs_items (id bigserial PRIMARY KEY, name text NOT NULL)",
];

fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

async fn run(db: &Db, ddl: &[&str], reuses_ids: bool) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    take();
    // The named savepoint: Rho is undone and still committed (unless its id was handed to Sigma).
    db.transaction::<_, _, Error>(async |tx| {
        Item::new().set(Item::name, "Pi").create().on(tx).await?;
        let a = tx.savepoint("a").await?;
        Item::new().set(Item::name, "Rho").create().on(&a).await?;
        a.rollback_to().await?;
        Item::new().set(Item::name, "Sigma").create().on(&a).await?;
        a.release().await?;
        Ok(())
    })
    .await?;
    let log = take();
    let names: Vec<String> = Item::query()
        .order(Item::id)
        .select(Item::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(names, ["Pi", "Sigma"]);
    assert!(log.iter().all(|l| l.starts_with("commit:")), "{log:?}");
    // SQLite gives Rho's id to Sigma, so Rails folds the two instances into one commit.
    let expect = if reuses_ids { 2 } else { 3 };
    assert_eq!(log.len(), expect, "{log:?}");
    assert!(log.contains(&"commit:Pi".to_owned()));

    // A requires_new block does track its writes: its commit callbacks are dropped and its rollback callbacks run.
    db.transaction::<_, _, Error>(async |tx| {
        tx.transaction::<_, _, Error>(async |sp| {
            Item::new().set(Item::name, "Mu").create().on(sp).await?;
            sp.set_rollback_only();
            Ok(())
        })
        .await?;
        Ok(())
    })
    .await?;
    assert_eq!(take(), ["rollback:Mu"]);
    Ok(())
}

#[tokio::test]
async fn raw_savepoint_rollback() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &SQLITE_DDL, true).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xe_raw_savepoint: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, &POSTGRES_DDL, false).await?;
    raw::execute("DROP TABLE xe_rs_items").run().on(&db).await?;
    Ok(())
}
