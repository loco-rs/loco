//! `run_after_transaction_callbacks_in_order_defined` (D2108): the pool's setting decides the order of a
//! model's `after_commit` / `after_rollback` callbacks (written order by default, as in a new Rails 8.1
//! app); a chain's `commit_in_reverse_order()` / `commit_in_definition_order()` wins over it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::prelude::*;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(s: &str) {
    LOG.lock().unwrap().push(s.to_owned());
}

fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

#[model(table_name = "xb_co_notes", callbacks)]
pub struct Plain {
    pub id: Id<Plain>,
    pub title: String,
}

impl Callbacks for Plain {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_commit(|_, _| log("plain:first"))
            .after_commit(|_, _| log("plain:second"))
            .after_rollback(|_, _| log("plain:rb1"))
            .after_rollback(|_, _| log("plain:rb2"));
    }
}

#[model(table_name = "xb_co_notes", callbacks)]
pub struct Reversed {
    pub id: Id<Reversed>,
    pub title: String,
}

impl Callbacks for Reversed {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .commit_in_reverse_order()
            .after_commit(|_, _| log("rev:first"))
            .after_commit(|_, _| log("rev:second"));
    }
}

async fn db(in_order: Option<bool>) -> Db {
    let mut options = loco_orm::ConnectOptions::new("sqlite::memory:");
    if let Some(on) = in_order {
        options = options.run_after_transaction_callbacks_in_order_defined(on);
    }
    let db = Db::connect_with(options).await.unwrap();
    loco_orm::raw::execute(
        "create table xb_co_notes (id integer primary key, title text not null)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    db
}

/// One test: the callbacks log to one shared list, so the two halves must not run in parallel.
#[tokio::test]
async fn commit_callback_order() {
    the_default_is_the_written_order().await;
    the_pool_setting_reverses_it_and_a_chain_overrides_it().await;
}

async fn the_default_is_the_written_order() {
    let db = db(None).await;
    take();
    Plain::new()
        .set(Plain::title, "a")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(take(), ["plain:first", "plain:second"]);
    let _: Result<()> = db
        .transaction(async |tx| {
            Plain::new().set(Plain::title, "b").create().on(tx).await?;
            Err(Error::RolledBack)
        })
        .await;
    assert_eq!(take(), ["plain:rb1", "plain:rb2"]);
}

async fn the_pool_setting_reverses_it_and_a_chain_overrides_it() {
    let db = db(Some(false)).await;
    take();
    Plain::new()
        .set(Plain::title, "a")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(take(), ["plain:second", "plain:first"]);
    // A chain's own choice wins over the pool's.
    Reversed::new()
        .set(Reversed::title, "r")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(take(), ["rev:second", "rev:first"]);
    db.set_run_after_transaction_callbacks_in_order_defined(true);
    Plain::new()
        .set(Plain::title, "c")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(take(), ["plain:first", "plain:second"]);
    Reversed::new()
        .set(Reversed::title, "r2")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(take(), ["rev:second", "rev:first"]);
}
