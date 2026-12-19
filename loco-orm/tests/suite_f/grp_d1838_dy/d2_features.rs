//! Unit D2 (D163): changeset dirty-tracking additions and read-only columns.
//!
//! - `will_change(col)` (Rails `attribute_will_change!`): the column is in `changes()` with the
//!   same value before and after, and the update writes it.
//! - `clear_change(col)` (Rails `clear_attribute_change`): the value stays readable from the
//!   changeset, the column is no longer a pending change, the update does not write it.
//! - `#[column(readonly)]` (Rails `attr_readonly`): the create shape sets the column, the
//!   changeset has no setter for it (the compile-fail rows are in `loco-orm-conformance`).
//! - an upsert's `update_all_columns()` leaves a readonly column alone (Rails `updatable_columns`).
//! - `Keyed::query_constraints_list()` (Rails reflection).
//!
//! The SQL is the statement the pool sent, per dialect; the behaviour runs against SQLite
//! always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §69 is `guide_dirty`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d2_pirates")]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
    #[column(readonly)]
    pub ship: Option<String>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE d2_pirates (id INTEGER PRIMARY KEY AUTOINCREMENT, catchphrase TEXT UNIQUE, \
     parrot_id INTEGER, ship TEXT)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS d2_pirates",
    "CREATE TABLE d2_pirates (id bigserial PRIMARY KEY, catchphrase text UNIQUE, parrot_id integer, ship text)",
];

type Log = Arc<Mutex<Vec<String>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

/// The `UPDATE` a statement list holds, with its placeholders in the dialect's own style.
fn update_of(seen: &[String]) -> String {
    seen.iter()
        .find(|s| s.starts_with("UPDATE"))
        .cloned()
        .unwrap_or_else(|| format!("no UPDATE in {seen:?}"))
}

/// `pirate.catchphrase_will_change!` and `pirate.clear_catchphrase_change`, then a save.
async fn guide_dirty(db: &Db, log: &Log, sql_of_update: [&str; 2], dialect: usize) -> Result<()> {
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "arr")
        .set(Pirate::ship, "Pearl")
        .create()
        .on(db)
        .await?;
    // The create shape sets the readonly column.
    assert!(take(log)
        .iter()
        .any(|s| s.starts_with("INSERT") && s.contains(r#""ship""#)));

    // `will_change`: not changed; then changed with the same value on both sides.
    assert!(!pirate
        .clone()
        .change()
        .will_save_change_to(Pirate::catchphrase));
    let change = pirate.clone().change().will_change(Pirate::catchphrase);
    assert!(change.will_save_change_to(Pirate::catchphrase));
    assert_eq!(
        change.attribute_change(Pirate::catchphrase),
        Some((Some("arr".to_owned()), Some("arr".to_owned())))
    );
    // Assigning a value afterwards is an ordinary change.
    let change = change.set(Pirate::catchphrase, "arr matey!");
    assert_eq!(
        change.attribute_change(Pirate::catchphrase),
        Some((Some("arr".to_owned()), Some("arr matey!".to_owned())))
    );
    // `restore` drops a forced column too.
    assert!(!pirate
        .clone()
        .change()
        .will_change(Pirate::catchphrase)
        .restore(Pirate::catchphrase)
        .has_changes_to_save());
    // Only the forced column is written, with its stored value.
    let written = pirate
        .clone()
        .change()
        .will_change(Pirate::catchphrase)
        .update()
        .on(db)
        .await?;
    assert_eq!(written.catchphrase.as_deref(), Some("arr"));
    assert_eq!(update_of(&take(log)), sql_of_update[dialect]);

    // `clear_change`: the value is still read, the write is gone.
    let change = pirate.clone().change().set(Pirate::catchphrase, "Ahoy!");
    assert_eq!(
        change.attribute_change(Pirate::catchphrase),
        Some((Some("arr".to_owned()), Some("Ahoy!".to_owned())))
    );
    let change = change.clear_change(Pirate::catchphrase);
    assert_eq!(change.attribute_change(Pirate::catchphrase), None);
    assert_eq!(
        change.attribute(Pirate::catchphrase).as_deref(),
        Some("Ahoy!")
    );
    assert!(change.changes().is_empty() && !change.will_save_change_to(Pirate::catchphrase));
    let stored = change.update().on(db).await?;
    assert_eq!(stored.catchphrase.as_deref(), Some("arr"));
    assert!(take(log).iter().all(|s| !s.contains("Ahoy")));

    // `readonly`: set at create, read back, untouched by an update of the other columns.
    assert_eq!(pirate.ship.as_deref(), Some("Pearl"));
    let moved = pirate
        .change()
        .set(Pirate::parrot_id, 7)
        .update()
        .on(db)
        .await?;
    assert_eq!(moved.ship.as_deref(), Some("Pearl"));
    // `upsert_all` skips readonly columns on conflict: `ship` stays, `parrot_id` moves.
    Pirate::upsert(
        Pirate::new()
            .set(Pirate::catchphrase, "arr")
            .set(Pirate::parrot_id, 9)
            .set(Pirate::ship, "Other"),
    )
    .on_conflict(Pirate::catchphrase)
    .update_all_columns()
    .run()
    .on(db)
    .await?;
    let upserted = Pirate::find(moved.id).on(db).await?;
    assert_eq!(upserted.ship.as_deref(), Some("Pearl"));
    assert_eq!(upserted.parrot_id, Some(9));
    assert!(Pirate::query_constraints_list().is_none());
    Ok(())
}

const UPDATE_SQL: [&str; 2] = [
    r#"UPDATE "d2_pirates" SET "catchphrase" = ? WHERE "d2_pirates"."id" = ?"#,
    r#"UPDATE "d2_pirates" SET "catchphrase" = $1 WHERE "d2_pirates"."id" = $2"#,
];

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    let log = record(&db);
    guide_dirty(&db, &log, UPDATE_SQL, 0).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    let log = record(&db);
    guide_dirty(&db, &log, UPDATE_SQL, 1).await?;
    raw::execute("DROP TABLE d2_pirates").run().on(&db).await?;
    Ok(())
}
