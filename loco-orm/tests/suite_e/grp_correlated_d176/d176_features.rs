//! Unit H4 (D176): `HasManyOf::destroy`, `destroy_many` and `destroy_all` (Rails
//! `collection.destroy(record)`, `collection.destroy([a, b])`, `collection.destroy_all`): the
//! children are deleted through their own `DELETE` (callbacks run) whatever `dependent` says,
//! where `delete` honours it (a relation with no `dependent` clears the key). The behaviour runs
//! on SQLite always and Postgres when `ORM_PG_URL` is set; the statements are snapshotted on both.
//! `docs/guide/querying.md` §80.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d176_nests")]
#[has_many(birds: Bird, foreign_key = nest_id)]
pub struct Nest {
    pub id: Id<Nest>,
    pub name: String,
}

/// A `Bird` named "protected" refuses to be destroyed.
#[model(table_name = "d176_birds", callbacks)]
pub struct Bird {
    pub id: Id<Bird>,
    pub nest_id: Option<Id<Nest>>,
    pub name: String,
}

impl Callbacks for Bird {
    fn before_destroy(&self) -> Result<()> {
        if self.name == "protected" {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE d176_nests (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE d176_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, nest_id INTEGER, \
     name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS d176_birds",
    "DROP TABLE IF EXISTS d176_nests",
    "CREATE TABLE d176_nests (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE d176_birds (id bigserial PRIMARY KEY, nest_id bigint, name text NOT NULL)",
];

fn deletes(seen: &Mutex<Vec<String>>) -> Vec<String> {
    let all = seen.lock().unwrap();
    all.iter()
        .filter(|s| s.starts_with("DELETE") || s.starts_with("UPDATE"))
        .cloned()
        .collect()
}

async fn every_check(db: &Db, ddl: &[&str], pg: bool) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&seen);
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    let nest = Nest::new().set(Nest::name, "tree").create().on(db).await?;
    let other = Nest::new().set(Nest::name, "roof").create().on(db).await?;
    let birds = nest.assoc(Nest::birds);
    let mut made = Vec::new();
    for name in ["a", "b", "c"] {
        made.push(
            birds
                .create(Bird::new().set(Bird::name, name))
                .on(db)
                .await?,
        );
    }
    let stray = other
        .assoc(Nest::birds)
        .create(Bird::new().set(Bird::name, "stray"))
        .on(db)
        .await?;

    // `delete` of a relation with no `dependent` clears the key; `destroy` removes the row.
    seen.lock().unwrap().clear();
    assert_eq!(birds.delete(&made[0]).on(db).await?, 1);
    let cleared = deletes(&seen);
    assert_eq!(cleared.len(), 1);
    assert!(cleared[0].starts_with("UPDATE"), "{cleared:?}");
    assert_eq!(
        Bird::query().count().on(db).await?,
        4,
        "the cleared row is still there"
    );

    seen.lock().unwrap().clear();
    let destroyed = birds.destroy(&made[1]).on(db).await?;
    assert_eq!(destroyed.len(), 1);
    assert_eq!(
        destroyed[0].id, made[1].id,
        "the destroyed record is returned"
    );
    let removed = deletes(&seen);
    let expect = if pg {
        r#"DELETE FROM "d176_birds" WHERE "d176_birds"."id" = $1"#
    } else {
        r#"DELETE FROM "d176_birds" WHERE "d176_birds"."id" = ?"#
    };
    assert_eq!(removed, [expect]);
    assert_eq!(Bird::query().count().on(db).await?, 3);

    // Rails' `destroy` runs `destroy!` on the records it is given (`delete_records`): there is no read
    // and no owner check, so another owner's child goes too (D1938).
    assert_eq!(birds.destroy(&stray).on(db).await?.len(), 1);
    assert!(
        Bird::find(stray.id).on(db).await.is_err(),
        "the record handed in is destroyed"
    );

    // `destroy_many` and `destroy_all`: one transaction, each row through its own delete.
    let two = [
        birds
            .create(Bird::new().set(Bird::name, "d"))
            .on(db)
            .await?,
        birds
            .create(Bird::new().set(Bird::name, "e"))
            .on(db)
            .await?,
    ];
    seen.lock().unwrap().clear();
    let destroyed = birds.destroy_many(&two).on(db).await?;
    assert_eq!(
        destroyed.iter().map(|b| b.id).collect::<Vec<_>>(),
        [two[0].id, two[1].id]
    );
    assert_eq!(deletes(&seen).len(), 2);
    assert!(birds.destroy_many(&[]).on(db).await?.is_empty());

    // `destroy_all` answers the rows it destroyed, and only the owner's.
    let left = nest.related(Nest::birds).count().on(db).await?;
    assert_eq!(left, 1, "made[2] is the owner's last bird");
    let gone = birds.destroy_all().on(db).await?;
    assert_eq!(
        gone.iter().map(|b| b.name.as_str()).collect::<Vec<_>>(),
        ["c"]
    );
    assert_eq!(nest.related(Nest::birds).count().on(db).await?, 0);
    assert_eq!(
        other.related(Nest::birds).count().on(db).await?,
        0,
        "the stray was destroyed above"
    );

    // The child's callbacks run: a refused destroy is an error and keeps the row.
    let keeper = birds
        .create(Bird::new().set(Bird::name, "protected"))
        .on(db)
        .await?;
    assert!(birds.destroy(&keeper).on(db).await.is_err());
    assert!(birds.destroy_all().on(db).await.is_err());
    assert_eq!(nest.related(Nest::birds).count().on(db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL, false).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d176_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL, true).await?;
    for statement in ["DROP TABLE d176_birds", "DROP TABLE d176_nests"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
