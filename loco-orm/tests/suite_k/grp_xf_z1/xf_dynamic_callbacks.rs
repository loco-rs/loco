//! Rails' mutable callback chains (D2521, queue 205, coordinator ruling): `set_callback(:commit, :after, name, on:)`
//! and `skip_callback` at run time, per pool, layered over the static `Callbacks`. After-commit callbacks run
//! in reverse of the order set (`run_after_transaction_callbacks_in_order_defined` is false in Rails' own suite
//! and in `ConnectOptions` by default only when the caller says so); `on:` limits one to an operation. SQLite.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, CallbackPhase, ConnectOptions, Db, Op};

#[model(table_name = "xf_dyn_topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: String,
}

async fn db(in_order: bool) -> Db {
    let db = Db::connect_with(
        ConnectOptions::new("sqlite::memory:")
            .max_connections(1)
            .run_after_transaction_callbacks_in_order_defined(in_order),
    )
    .await
    .unwrap();
    raw::execute(
        "CREATE TABLE xf_dyn_topics (id integer primary key autoincrement, title text not null)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    db
}

fn recorder(db: &Db, name: &'static str, on: Option<Op>, log: &Arc<Mutex<Vec<&'static str>>>) {
    let log = log.clone();
    db.set_callback::<Topic>(CallbackPhase::AfterCommit, name, on, move |_, _| {
        log.lock().unwrap().push(name);
    });
}

#[tokio::test]
async fn set_skip_and_on_filters() {
    let db = db(false).await;
    let log = Arc::new(Mutex::new(Vec::new()));
    recorder(&db, "one", Some(Op::Update), &log);
    recorder(&db, "two", Some(Op::Update), &log);
    let topic = Topic::new()
        .set(Topic::title, "a")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(
        log.lock().unwrap().is_empty(),
        "on: update does not run for a create"
    );
    topic
        .clone()
        .change()
        .set(Topic::title, "b")
        .update()
        .on(&db)
        .await
        .unwrap();
    // Reverse of the order set.
    assert_eq!(*log.lock().unwrap(), ["two", "one"]);
    log.lock().unwrap().clear();
    db.skip_callback::<Topic>(CallbackPhase::AfterCommit, "two");
    topic
        .clone()
        .change()
        .set(Topic::title, "c")
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(*log.lock().unwrap(), ["one"]);
    log.lock().unwrap().clear();
    // Setting the name again puts it last in the chain and turns it back on.
    recorder(&db, "two", Some(Op::Update), &log);
    topic
        .change()
        .set(Topic::title, "d")
        .update()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(*log.lock().unwrap(), ["two", "one"]);
    db.reset_callbacks();
    log.lock().unwrap().clear();
    Topic::new()
        .set(Topic::title, "e")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert!(log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn in_order_runs_in_definition_order() {
    let db = db(true).await;
    let log = Arc::new(Mutex::new(Vec::new()));
    recorder(&db, "one", None, &log);
    recorder(&db, "two", None, &log);
    Topic::new()
        .set(Topic::title, "a")
        .create()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(*log.lock().unwrap(), ["one", "two"]);
}
