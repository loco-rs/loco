//! Unit XF (corpus app `lifecycle`, D1885): `update_columns` (Rails `update_column(s)`) writes the
//! assigned columns and nothing else: no validation, callbacks, `updated_at` or lock bump; and an
//! update whose `updated_at` stamp equals the stored value (a frozen clock) leaves it out of the `SET`
//! (Rails sees no change). SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use std::sync::{Arc, Mutex};

use common::dbs;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Dialect};

/// The tests share `LOG`: one at a time.
static GATE: scratch::Serial = scratch::Serial::new("xf_lifecycle_GATE");

static LOG: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

#[model(table_name = "xfl_items", callbacks)]
pub struct Item {
    pub id: Id<Item>,
    #[validate(presence)]
    pub title: String,
    pub views: i32,
    pub updated_at: Timestamp,
}

impl Callbacks for Item {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|_| {
            LOG.lock().unwrap().push("before_save");
            Ok(())
        });
    }
}

/// The `SET` list of an `UPDATE` (before its `WHERE`).
fn set_of(sql: &str) -> &str {
    sql.split(" WHERE ").next().unwrap()
}

async fn schema(db: &Db) {
    let (pk, ts) = match db.dialect() {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT"),
        _ => ("bigserial PRIMARY KEY", "timestamptz"),
    };
    raw::execute("DROP TABLE IF EXISTS xfl_items")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE xfl_items (id {pk}, title text NOT NULL, views integer NOT NULL, updated_at {ts} NOT NULL)"
    ))
    .run().on(db)
    .await
    .unwrap();
}

#[tokio::test]
async fn update_columns_writes_only_the_assigned_columns() {
    let _gate = GATE.lock().await;
    for db in dbs("xf_lifecycle_columns").await {
        schema(&db).await;
        let item = Item::new()
            .set(Item::title, "a")
            .set(Item::views, 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        LOG.lock().unwrap().clear();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&seen);
        db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));

        // A blank title would fail the validation; `update_columns` skips it, and every callback.
        let stored = item
            .change()
            .set(Item::title, "")
            .set(Item::views, 5)
            .update_columns()
            .on(&db)
            .await
            .unwrap();
        assert_eq!((stored.title.as_str(), stored.views), ("", 5));
        assert_eq!(
            stored.updated_at, item.updated_at,
            "updated_at is not stamped"
        );
        assert!(LOG.lock().unwrap().is_empty(), "no callbacks");
        let updates: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("UPDATE"))
            .cloned()
            .collect();
        assert_eq!(updates.len(), 1);
        assert!(
            !set_of(&updates[0]).contains("updated_at"),
            "{}",
            updates[0]
        );
        assert!(
            updates[0].find("\"title\"").unwrap() < updates[0].find("\"views\"").unwrap(),
            "table order"
        );

        // An unchanged value is still written (Rails sends the assigned attributes as given).
        item.change()
            .set(Item::views, 1)
            .update_columns()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            seen.lock()
                .unwrap()
                .iter()
                .filter(|s| s.starts_with("UPDATE"))
                .count(),
            2
        );
    }
}

/// SQLite, then Postgres when configured, both on a clock that never moves.
async fn frozen(name: &str) -> Vec<Db> {
    let at: Timestamp = "2026-12-10T12:00:00Z".parse().unwrap();
    let mut out = vec![Db::connect_with(
        loco_orm::ConnectOptions::new("sqlite::memory:")
            .max_connections(1)
            .clock(loco_orm::FixedClock(at)),
    )
    .await
    .unwrap()];
    if let Ok(url) = crate::common::pg_server_url() {
        let admin = Db::connect(&url).await.unwrap();
        raw::execute(&format!("DROP SCHEMA IF EXISTS {name} CASCADE"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA {name}"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        admin.close().await;
        let sep = if url.contains('?') { '&' } else { '?' };
        out.push(
            Db::connect_with(
                loco_orm::ConnectOptions::new(format!(
                    "{url}{sep}options=-c%20search_path%3D{name}"
                ))
                .clock(loco_orm::FixedClock(at)),
            )
            .await
            .unwrap(),
        );
    }
    out
}

#[tokio::test]
async fn an_unchanged_updated_at_is_not_in_the_set() {
    let _gate = GATE.lock().await;
    for db in frozen("xf_lifecycle_stamp").await {
        schema(&db).await;
        let item = Item::new()
            .set(Item::title, "a")
            .set(Item::views, 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&seen);
        db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
        // The clock has not moved since the create: the stamp equals the stored `updated_at`, which
        // Rails does not see as a change.
        item.change()
            .set(Item::views, 2)
            .update()
            .on(&db)
            .await
            .unwrap();
        let updates: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("UPDATE"))
            .cloned()
            .collect();
        assert_eq!(updates.len(), 1);
        assert!(
            !set_of(&updates[0]).contains("updated_at"),
            "{}",
            updates[0]
        );
    }
}

/// Rails restores `id`, `new_record?` and `destroyed?` of a record created or destroyed in a rolled-back
/// transaction. Loco's answer is the types (D1885): the value cannot leave the closure unless it is returned
/// or captured, and when it does it is only a value: the row is gone. Returning an `Item` from a closure that
/// then errors loses it with the `Err`; one captured by the caller names no row after the rollback.
#[allow(
    clippy::no_effect_underscore_binding,
    reason = "the binding keeps the value alive until the closure ends"
)]
#[tokio::test]
async fn a_value_that_escapes_a_rolled_back_closure_names_no_row() {
    let _gate = GATE.lock().await;
    for db in dbs("xf_lifecycle_escape").await {
        schema(&db).await;
        let mut escaped: Option<Item> = None;
        let outcome: Result<Item, loco_orm::Error> = db
            .transaction(async |tx| {
                let made = Item::new()
                    .set(Item::title, "ghost")
                    .set(Item::views, 1)
                    .create()
                    .on(tx)
                    .await?;
                escaped = Some(made.clone());
                // The closure ends in an error after producing an `Item`: the commit never happens.
                let _kept = made;
                Err(loco_orm::Error::not_found("Item"))
            })
            .await;
        assert!(
            outcome.is_err(),
            "the Err replaces the Item the closure made"
        );
        let ghost = escaped.expect("captured inside the closure");
        assert!(
            Item::find(ghost.id).on(&db).await.is_err(),
            "no row after the rollback"
        );
        assert!(
            ghost.reload().on(&db).await.is_err(),
            "the escaped value reloads to NotFound"
        );
        assert_eq!(Item::query().count().on(&db).await.unwrap(), 0);

        // A delete inside a rolled-back transaction: the row is back.
        let stays = Item::new()
            .set(Item::title, "stays")
            .set(Item::views, 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        let tx = db.begin().await.unwrap();
        let key = stays.id;
        stays.destroy().on(&tx).await.unwrap();
        tx.rollback().await.unwrap();
        assert!(Item::find(key).on(&db).await.is_ok());
    }
}
