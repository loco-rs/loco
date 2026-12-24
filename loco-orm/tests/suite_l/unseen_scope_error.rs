//! A statement with no database to run on is reported when its result is dropped, once, and
//! not when somebody looked at the error.

use std::sync::{Mutex, OnceLock};

use loco_orm::error::on_unseen_scope_error;
use loco_orm::prelude::*;

use crate::common;

#[model(table_name = "use_marks")]
pub struct UseMark {
    pub id: Id<UseMark>,
    pub n: i64,
}

type Seen = Vec<(String, Option<String>)>;

/// The reports made on this thread's test, told apart by the function they name.
fn reports() -> &'static Mutex<Seen> {
    static REPORTS: OnceLock<Mutex<Seen>> = OnceLock::new();
    REPORTS.get_or_init(|| {
        on_unseen_scope_error(&[], |message, place| {
            reports()
                .lock()
                .unwrap()
                .push((message.to_string(), place.map(ToString::to_string)));
        });
        Mutex::default()
    })
}

/// The reports that name `function`, or the `line` of its statement: a function that was inlined
/// has no name in the backtrace.
fn reported_in(function: &str, line: u32) -> Vec<String> {
    let at = format!("suite_l/unseen_scope_error.rs:{line}");
    reports()
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, place)| {
            place
                .as_deref()
                .is_some_and(|p| p.contains(function) || p.ends_with(&at))
        })
        .map(|(message, _)| message.clone())
        .collect()
}

const DROPPED_WRITE_LINE: u32 = line!() + 2;
async fn dropped_write() -> loco_orm::Result<()> {
    UseMark::new().set(UseMark::n, 1).create().await?;
    Ok(())
}

const LOOKED_AT_WRITE_LINE: u32 = line!() + 2;
async fn looked_at_write() -> loco_orm::Result<()> {
    UseMark::new().set(UseMark::n, 1).create().await?;
    Ok(())
}

const DROPPED_BESIDE_A_GUARD_LINE: u32 = line!() + 2;
async fn dropped_beside_a_guard() {
    let _ = UseMark::query().count().await;
}

#[tokio::test]
async fn a_dropped_error_is_reported_once() {
    reports();
    let task = tokio::spawn(dropped_write());
    while !task.is_finished() {
        tokio::task::yield_now().await;
    }
    drop(task);
    let found = reported_in("dropped_write", DROPPED_WRITE_LINE);
    assert_eq!(found.len(), 1, "{:?}", reports().lock().unwrap());
    assert!(found[0].contains("no database in scope"), "{found:?}");
    assert!(found[0].contains("Loco's `spawn`"), "{found:?}");
}

#[tokio::test]
async fn an_error_somebody_looked_at_is_not_reported() {
    reports();
    let error = tokio::spawn(looked_at_write()).await.unwrap().unwrap_err();
    let copy = error.clone();
    assert!(copy.to_string().contains("no database in scope"));
    drop((copy, error));
    assert_eq!(
        reported_in("looked_at_write", LOOKED_AT_WRITE_LINE),
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn a_dropped_miss_of_an_open_guard_is_reported() {
    reports();
    let db = common::sqlite().await;
    db.scope(async {
        let tx = db.begin().await.unwrap();
        dropped_beside_a_guard().await;
        tx.rollback().await.unwrap();
    })
    .await;
    let found = reported_in("dropped_beside_a_guard", DROPPED_BESIDE_A_GUARD_LINE);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains(".on(&tx)"), "{found:?}");
}
