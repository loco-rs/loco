//! A create, update or destroy that opens its own pool transaction runs its body through one
//! shared, non-generic transaction (write.rs `in_transaction`), and hands its row back through a
//! slot of its own. A body that fails rolls the transaction back and returns its own error,
//! unchanged; one that succeeds commits and returns the row as stored. SQLite always runs;
//! PostgreSQL runs after it, in the same test, when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::cell::Cell;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

thread_local! {
    static FAIL: Cell<bool> = const { Cell::new(false) };
}

fn set_fail(on: bool) {
    FAIL.with(|f| f.set(on));
}

const BOOM: &str = "tx body boom";

/// `after_write` runs after the statement, inside the write's transaction, on every create,
/// update and destroy: an `Err` there must take the statement back.
#[model(table_name = "tx_body_rows", callbacks)]
pub struct TxBodyRow {
    pub id: Id<TxBodyRow>,
    pub title: String,
}

impl Callbacks for TxBodyRow {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        if FAIL.with(Cell::get) {
            return Err(Error::Configuration(BOOM.into()));
        }
        Ok(())
    }
}

/// The statements the pool runs, from the moment this is called.
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = seen.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().trim().to_owned()));
        Self(seen)
    }

    /// `(BEGIN, COMMIT, ROLLBACK)` counts since the last call.
    fn transactions(&self) -> (usize, usize, usize) {
        let seen = std::mem::take(&mut *self.0.lock().unwrap());
        let count = |word: &str| seen.iter().filter(|s| s.starts_with(word)).count();
        (count("BEGIN"), count("COMMIT"), count("ROLLBACK"))
    }
}

fn is_boom(error: &Error) -> bool {
    matches!(error, Error::Configuration(message) if message == BOOM)
}

async fn titles(db: &Db) -> Result<Vec<String>> {
    let rows = TxBodyRow::query().order(TxBodyRow::id).all().on(db).await?;
    Ok(rows.into_iter().map(|row| row.title).collect())
}

async fn run(db: &Db) -> Result<()> {
    let pk = match db.dialect() {
        Dialect::Sqlite => "INTEGER PRIMARY KEY AUTOINCREMENT",
        _ => "bigserial PRIMARY KEY",
    };
    raw::execute("DROP TABLE IF EXISTS tx_body_rows")
        .run()
        .on(db)
        .await?;
    raw::execute(&format!(
        "CREATE TABLE tx_body_rows (id {pk}, title TEXT NOT NULL)"
    ))
    .run()
    .on(db)
    .await?;
    let seen = Seen::on(db);

    // Create: the failing body's row is gone, its error comes back as it was raised.
    set_fail(true);
    let error = TxBodyRow::new()
        .set(TxBodyRow::title, "lost")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert!(is_boom(&error), "create returned {error:?}");
    assert_eq!(seen.transactions(), (1, 0, 1), "create rolled back");
    assert!(
        titles(db).await?.is_empty(),
        "the failed create left no row"
    );

    // A create that succeeds commits and returns the row as stored.
    set_fail(false);
    let kept = TxBodyRow::new()
        .set(TxBodyRow::title, "kept")
        .create()
        .on(db)
        .await?;
    assert_eq!(kept.title, "kept");
    assert_eq!(seen.transactions(), (1, 1, 0), "create committed");
    assert_eq!(titles(db).await?, ["kept"]);

    // Update: the failing body's change is taken back.
    set_fail(true);
    let error = kept
        .clone()
        .change()
        .set(TxBodyRow::title, "lost")
        .update()
        .on(db)
        .await
        .unwrap_err();
    assert!(is_boom(&error), "update returned {error:?}");
    assert_eq!(seen.transactions(), (1, 0, 1), "update rolled back");
    assert_eq!(
        titles(db).await?,
        ["kept"],
        "the failed update changed nothing"
    );

    set_fail(false);
    let changed = kept
        .clone()
        .change()
        .set(TxBodyRow::title, "changed")
        .update()
        .on(db)
        .await?;
    assert_eq!((changed.id, changed.title.as_str()), (kept.id, "changed"));
    assert_eq!(seen.transactions(), (1, 1, 0), "update committed");
    assert_eq!(titles(db).await?, ["changed"]);

    // Destroy: the failing body's delete is taken back, the row stays.
    set_fail(true);
    let error = changed.clone().destroy().on(db).await.unwrap_err();
    assert!(is_boom(&error), "destroy returned {error:?}");
    assert_eq!(seen.transactions(), (1, 0, 1), "destroy rolled back");
    assert_eq!(
        titles(db).await?,
        ["changed"],
        "the failed destroy kept the row"
    );

    set_fail(false);
    changed.destroy().on(db).await?;
    assert_eq!(seen.transactions(), (1, 1, 0), "destroy committed");
    assert!(titles(db).await?.is_empty());

    raw::execute("DROP TABLE tx_body_rows").run().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn tx_body_rollback() -> Result<()> {
    let path = scratch::path(format!("tx_body_rollback_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", path.to_path_buf().display());
    let db = Db::connect(&url).await?;
    run(&db).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("tx_body_rollback: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db).await
}
