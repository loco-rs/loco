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

/// Whether `place` is in `function`: by its name, or by the line when the compiler inlined it
/// and the backtrace has no name.
fn is_in(place: &str, function: &str) -> bool {
    let source = include_str!("unseen_scope_error.rs");
    let start = source.find(&format!("async fn {function}(")).unwrap();
    let end = start + source[start..].find("\n}").unwrap();
    let line = |at: usize| source[..at].lines().count();
    place.contains(function)
        || place
            .split_once("unseen_scope_error.rs:")
            .and_then(|(_, n)| n.trim_end_matches(')').parse().ok())
            .is_some_and(|n: usize| (line(start)..=line(end) + 1).contains(&n))
}

fn reported_in(function: &str) -> Vec<String> {
    reports()
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, place)| place.as_deref().is_some_and(|p| is_in(p, function)))
        .map(|(message, _)| message.clone())
        .collect()
}

async fn dropped_write() -> loco_orm::Result<()> {
    UseMark::new().set(UseMark::n, 1).create().await?;
    Ok(())
}

async fn looked_at_write() -> loco_orm::Result<()> {
    UseMark::new().set(UseMark::n, 1).create().await?;
    Ok(())
}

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
    let found = reported_in("dropped_write");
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
    assert_eq!(reported_in("looked_at_write"), Vec::<String>::new());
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
    let found = reported_in("dropped_beside_a_guard");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains(".on(&tx)"), "{found:?}");
}

async fn dropped_provided_method() -> loco_orm::Result<()> {
    UseMark::count().await?;
    Ok(())
}

/// `count` is a method of the `Model` trait on the app's own type: the place is its caller.
#[tokio::test]
async fn the_place_is_the_caller_of_a_provided_method() {
    reports();
    let _ = tokio::spawn(dropped_provided_method()).await;
    let found = reported_in("dropped_provided_method");
    assert_eq!(found.len(), 1, "{:?}", reports().lock().unwrap());
}
