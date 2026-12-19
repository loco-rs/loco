//! Unit Y1 (D123): dirty tracking on a changeset, `saved_changes` after a write, and
//! `create_with` / equality defaults on a query. The statement text is snapshotted for
//! SQLite and PostgreSQL; the behaviour runs on SQLite always and PostgreSQL when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §59 is `guide_dirty` and `guide_create_with`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, StatementEvent};

#[model(table_name = "y1_birds")]
pub struct Bird {
    pub id: Id<Bird>,
    pub name: String,
    pub color: Option<String>,
    pub legs: i32,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE y1_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT NOT NULL, color TEXT, legs INTEGER NOT NULL DEFAULT 2)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS y1_birds",
    "CREATE TABLE y1_birds (id bigserial PRIMARY KEY, name text NOT NULL, color text, \
     legs integer NOT NULL DEFAULT 2)",
];

/// Every statement a block sends, as `(sql, binds)` text.
fn watch(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e: &StatementEvent<'_>| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

/// `bird.change().color("green")`: what the changeset reports before it is written.
async fn guide_dirty(db: &Db) -> Result<()> {
    let bird = Bird::new()
        .set(Bird::name, "hen")
        .set(Bird::legs, 2)
        .create()
        .on(db)
        .await?;
    let change = bird
        .clone()
        .change()
        .set(Bird::name, "cock")
        .set(Bird::legs, 2);
    assert!(change.has_changes_to_save());
    // `legs` is set to the value it already has: not a change.
    assert!(change.changed()[0].is(Bird::name));
    assert_eq!(change.changed().len(), 1);
    assert!(change.will_save_change_to(Bird::name));
    assert!(!change.will_save_change_to(Bird::legs));
    assert_eq!(change.attribute_was(Bird::name).as_deref(), Some("hen"));
    assert_eq!(
        change.attribute_change(Bird::name),
        Some((Some("hen".to_owned()), Some("cock".to_owned())))
    );
    assert_eq!(change.attribute(Bird::name).as_deref(), Some("cock"));

    // Taking a change back leaves nothing to write.
    let restored = change.restore(Bird::name);
    assert!(!restored.has_changes_to_save());

    // After the write, what it changed.
    let saved = bird
        .clone()
        .change()
        .set(Bird::name, "cock")
        .set(Bird::color, "grey")
        .update_saved()
        .on(db)
        .await?;
    assert!(saved.has_saved_changes());
    assert_eq!(saved.saved_changes().len(), 2);
    assert!(saved.saved_change_to_attribute(Bird::color));
    assert_eq!(
        saved.saved_change_to(Bird::color),
        Some((None, Some("grey".to_owned())))
    );
    assert_eq!(
        saved.attribute_before_last_save(Bird::name).as_deref(),
        Some("hen")
    );
    assert_eq!(saved.attribute_before_last_save(Bird::legs), Some(2));
    // The saved row reads through to the record.
    assert_eq!(saved.name, "cock");

    // A write that changes nothing saved nothing.
    let again = saved
        .into_record()
        .change()
        .set(Bird::name, "cock")
        .update_saved()
        .on(db)
        .await?;
    assert!(!again.has_saved_changes());
    Ok(())
}

/// `Bird.where(color: "green").create_with(legs: 4).create(name: "x")`.
async fn guide_create_with(db: &Db) -> Result<()> {
    // The query's equality conditions are the new row's values.
    let green = || Bird::query().filter(Bird::color.eq("green"));
    let parrot = green()
        .create(Bird::new().set(Bird::name, "parrot"))
        .on(db)
        .await?;
    assert_eq!(parrot.color.as_deref(), Some("green"));
    assert_eq!(parrot.legs, 2);

    // `create_with` goes over them, and later calls over earlier ones.
    let scope = green()
        .create_with(Bird::new().set(Bird::color, "blue"))
        .create_with(Bird::new().set(Bird::color, "red"));
    assert_eq!(
        scope.scope_for_create().get(Bird::color).as_deref(),
        Some("red")
    );
    let canary = scope
        .clone()
        .create(Bird::new().set(Bird::name, "canary").set(Bird::legs, 4))
        .on(db)
        .await?;
    assert_eq!(canary.color.as_deref(), Some("red"));
    assert_eq!(canary.legs, 4);

    // What `create` is given wins; `without_create_with` forgets the defaults.
    let owl = scope
        .clone()
        .create(Bird::new().set(Bird::name, "owl").set(Bird::color, "brown"))
        .on(db)
        .await?;
    assert_eq!(owl.color.as_deref(), Some("brown"));
    let back = scope.without_create_with();
    assert_eq!(
        back.scope_for_create().get(Bird::color).as_deref(),
        Some("green")
    );

    // `first_or_create`: the existing row, or a new one made through the query.
    let (found, created) = green()
        .first_or_create(Bird::new().set(Bird::name, "other"))
        .on(db)
        .await?;
    assert!(!created);
    assert_eq!(found.id, parrot.id);
    let (made, created) = Bird::query()
        .filter(Bird::name.eq("bob"))
        .create_with(Bird::new().set(Bird::color, "teal"))
        .first_or_create(Bird::new())
        .on(db)
        .await?;
    assert!(created);
    assert_eq!(made.color.as_deref(), Some("teal"));
    let (same, created) = Bird::query()
        .filter(Bird::name.eq("bob"))
        .create_with(Bird::new().set(Bird::color, "pink"))
        .first_or_create(Bird::new())
        .on(db)
        .await?;
    assert!(!created && same.id == made.id);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log = watch(db);
    guide_dirty(db).await?;
    // The update sends only the columns that changed.
    let updates: Vec<String> = log
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.starts_with("UPDATE"))
        .cloned()
        .collect();
    assert_eq!(
        updates.len(),
        1,
        "the no-op write sends no UPDATE: {updates:?}"
    );
    let set = updates[0].split("RETURNING").next().unwrap();
    assert!(set.contains(r#""name" = "#) && set.contains(r#""color" = "#));
    assert!(!set.contains(r#""legs""#));
    guide_create_with(db).await?;
    // `create` through a query inserts the equality condition as a column.
    let inserts: Vec<String> = log
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.starts_with("INSERT"))
        .cloned()
        .collect();
    let green = inserts.iter().find(|s| {
        s.contains(r#""color""#) && !s.split("RETURNING").next().unwrap().contains(r#""legs""#)
    });
    assert!(
        green.is_some(),
        "an insert holding name and color only: {inserts:?}"
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("y1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE y1_birds").run().on(&db).await?;
    Ok(())
}
