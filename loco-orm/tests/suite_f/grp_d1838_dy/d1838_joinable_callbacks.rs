//! D1838: a transaction begun with `joinable(false)` runs commit callbacks the way Rails does
//! for a transaction under a non-joinable parent (`run_commit_callbacks`,
//! `transaction.rb:529`): a write made straight on it commits as it ends, and its outermost
//! block commits its writes at the block's end. SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::exec::TxOptions;
use loco_orm::prelude::*;
use loco_orm::raw;
use std::sync::Mutex;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn log(s: String) {
    LOG.lock().unwrap().push(s);
}
fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(callbacks, table_name = "d1838_jc")]
pub struct Jc {
    pub id: Id<Jc>,
    pub name: String,
}

impl Callbacks for Jc {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_commit(|r, _| log(format!("commit:{}", r.name)))
            .after_rollback(|r, _| log(format!("rollback:{}", r.name)));
    }
}

async fn check(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    take();
    // joinable (default): commit callbacks wait for the outermost commit
    db.transaction::<_, _, Error>(async |tx| {
        Jc::new().set(Jc::name, "j1").create().on(tx).await?;
        assert!(take().is_empty());
        Ok(())
    })
    .await
    .unwrap();
    assert_eq!(take(), ["commit:j1"]);
    // joinable(false): the write commits as it ends, and a rolled-back inner block rolls back at once
    db.transaction_with::<_, _, Error>(TxOptions::new().joinable(false), async |tx| {
        Jc::new().set(Jc::name, "n1").create().on(tx).await?;
        assert_eq!(take(), ["commit:n1"]);
        tx.transaction::<_, _, Error>(async |sp| {
            Jc::new().set(Jc::name, "n2").create().on(sp).await?;
            sp.set_rollback_only();
            Ok(())
        })
        .await?;
        assert_eq!(take(), ["rollback:n2"]);
        tx.transaction::<_, _, Error>(async |sp| {
            Jc::new().set(Jc::name, "n3").create().on(sp).await?;
            assert!(take().is_empty());
            Ok(())
        })
        .await?;
        assert_eq!(take(), ["commit:n3"]);
        Ok(())
    })
    .await
    .unwrap();
    assert!(take().is_empty());
}

#[tokio::test]
async fn sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    check(
        &db,
        &["CREATE TABLE d1838_jc (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"],
    )
    .await;
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skip: ORM_PG_URL not set");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    check(
        &db,
        &[
            "DROP TABLE IF EXISTS d1838_jc",
            "CREATE TABLE d1838_jc (id bigserial PRIMARY KEY, name text NOT NULL)",
        ],
    )
    .await;
    raw::execute("DROP TABLE d1838_jc")
        .run()
        .on(&db)
        .await
        .unwrap();
}
