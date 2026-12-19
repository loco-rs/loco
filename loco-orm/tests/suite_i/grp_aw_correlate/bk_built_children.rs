//! Children built in a `before_save` / `before_create` hook (unit AG, D416): the save inserts
//! them in its own transaction, on create and on update, and a failing child rolls the parent
//! back too. Runs against SQLite always and Postgres when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "bk_parents", callbacks)]
#[has_many(notes: BkNote, foreign_key = parent_id)]
pub struct BkParent {
    pub id: Id<BkParent>,
    pub name: String,
}

#[model(table_name = "bk_notes")]
pub struct BkNote {
    pub id: Id<BkNote>,
    pub parent_id: Option<Id<BkParent>>,
    pub body: String,
}

impl Callbacks for BkParent {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save_with_children(|draft, pending| {
            let name = draft.get(BkParent::name).unwrap_or_default();
            // The child of "bad" violates the table's CHECK, so its insert fails.
            let body = if name == "bad" {
                String::new()
            } else {
                format!("note for {name}")
            };
            pending.build(BkParent::notes, BkNote::new().set(BkNote::body, body));
            Ok(())
        });
    }
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE bk_parents (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE bk_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, parent_id INTEGER, body TEXT NOT NULL CHECK (body <> ''))",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS bk_notes",
    "DROP TABLE IF EXISTS bk_parents",
    "CREATE TABLE bk_parents (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE bk_notes (id bigserial PRIMARY KEY, parent_id bigint, body text NOT NULL CHECK (body <> ''))",
];

async fn built_children(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    // Create: the hook's child is inserted with the new parent's key.
    let parent = BkParent::new()
        .set(BkParent::name, "a")
        .create()
        .on(db)
        .await?;
    let notes = parent.related(BkParent::notes).all().on(db).await?;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].body, "note for a");

    // Update: the hook runs again and builds another child.
    parent
        .change()
        .set(BkParent::name, "b")
        .update()
        .on(db)
        .await?;
    assert_eq!(BkNote::query().count().on(db).await?, 2);

    // A failing child rolls the parent back too.
    let err = BkParent::new()
        .set(BkParent::name, "bad")
        .create()
        .on(db)
        .await;
    assert!(err.is_err());
    assert_eq!(BkParent::query().count().on(db).await?, 1);
    assert_eq!(BkNote::query().count().on(db).await?, 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    built_children(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("bk_built_children: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    built_children(&db, &POSTGRES_DDL).await
}
