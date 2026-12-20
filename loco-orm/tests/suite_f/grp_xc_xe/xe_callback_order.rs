//! Callback order Rails gets from declaration order (unit XE, D1836); the corpus app `workflow` runs the same shapes
//! against `ActiveRecord`.
//!
//! * `chain.autosave(relation)` also places the `accepts_nested_attributes_for` entries (they were saved after
//!   `after_save` whatever the marker said).
//! * `chain.dependents()` places the `dependent: :destroy` cascade among the `before_destroy` callbacks.
//! * A destroy queues its own commit and rollback callbacks before those of its dependents (Rails adds the record to
//!   the transaction when the destroy starts).
//!
//! SQLite always, Postgres when `ORM_PG_URL` is set. One test runs both so the shared event log is not interleaved.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Graph, NestedMany};

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn ev(name: &str) {
    LOG.lock().unwrap().push(name.to_owned());
}

fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

/// `has_many :kids` is declared first: its autosave and its dependents come before the callbacks.
#[model(table_name = "xe_co_parents", callbacks, params)]
#[has_many(kids: Kid, foreign_key = parent_id, dependent = delete, nested(allow_destroy))]
pub struct First {
    pub id: Id<First>,
    pub name: String,
}

impl Callbacks for First {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .autosave(Self::kids)
            .dependents()
            .before_destroy(|_| {
                ev("first.before_destroy");
                Ok(())
            })
            .after_create(|_| {
                ev("first.after_create");
                Ok(())
            })
            .after_save(|_| {
                ev("first.after_save");
                Ok(())
            })
            .after_commit(|_, _| ev("first.commit"));
    }
}

/// The callbacks are registered before `has_many :kids`: the cascade and the autosave come after them.
#[model(table_name = "xe_co_parents", callbacks, params)]
#[has_many(kids: Kid, foreign_key = parent_id, dependent = delete, nested(allow_destroy))]
pub struct Last {
    pub id: Id<Last>,
    pub name: String,
}

impl Callbacks for Last {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_destroy(|_| {
                ev("last.before_destroy");
                Ok(())
            })
            .after_create(|_| {
                ev("last.after_create");
                Ok(())
            })
            .after_save(|_| {
                ev("last.after_save");
                Ok(())
            })
            .after_commit(|_, _| ev("last.commit"))
            .autosave(Self::kids)
            .dependents();
    }
}

#[model(table_name = "xe_co_kids", callbacks, params)]
pub struct Kid {
    pub id: Id<Kid>,
    pub parent_id: i64,
    pub title: String,
}

impl Callbacks for Kid {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_save(|_| {
                ev("kid.after_save");
                Ok(())
            })
            .before_destroy(|_| {
                ev("kid.before_destroy");
                Ok(())
            })
            .after_commit(|_, _| ev("kid.commit"));
    }
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE xe_co_parents (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE xe_co_kids (id INTEGER PRIMARY KEY AUTOINCREMENT, parent_id INTEGER NOT NULL, title TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS xe_co_parents",
    "DROP TABLE IF EXISTS xe_co_kids",
    "CREATE TABLE xe_co_parents (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE xe_co_kids (id bigserial PRIMARY KEY, parent_id bigint NOT NULL, title text NOT NULL)",
];

fn kids(titles: &[&str]) -> NestedMany<KidParams> {
    NestedMany::from(
        titles
            .iter()
            .map(|t| KidParams::new().title(*t))
            .collect::<Vec<_>>(),
    )
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }

    // autosave first: the entries are saved before the parent's own after_create (Rails: `has_many` declared first).
    take();
    let first = Graph::create(First::new().set(First::name, "a"))
        .nested(First::kids, kids(&["x", "y"]))
        .save()
        .on(db)
        .await?;
    assert_eq!(
        take(),
        [
            "kid.after_save",
            "kid.after_save",
            "first.after_create",
            "first.after_save",
            "first.commit",
            "kid.commit",
            "kid.commit"
        ]
    );
    // autosave last: after the callbacks registered before it, still before after_save.
    let last = Graph::create(Last::new().set(Last::name, "b"))
        .nested(Last::kids, kids(&["z"]))
        .save()
        .on(db)
        .await?;
    assert_eq!(
        take(),
        [
            "last.after_create",
            "kid.after_save",
            "last.after_save",
            "last.commit",
            "kid.commit"
        ]
    );

    // dependents first: the cascade, then before_destroy; the parent's commit callback is queued first.
    first.destroy().on(db).await?;
    assert_eq!(
        take(),
        [
            "kid.before_destroy",
            "kid.before_destroy",
            "first.before_destroy",
            "first.commit",
            "kid.commit",
            "kid.commit"
        ]
    );
    // dependents last: before_destroy, then the cascade.
    last.destroy().on(db).await?;
    assert_eq!(
        take(),
        [
            "last.before_destroy",
            "kid.before_destroy",
            "last.commit",
            "kid.commit"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn callback_order() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &SQLITE_DDL).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xe_callback_order: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, &POSTGRES_DDL).await?;
    for table in ["xe_co_kids", "xe_co_parents"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
