//! Dependent cascades that come back to their start (unit G2, D188): a `has_one` with
//! `dependent = delete` whose child has a `belongs_to` with `dependent = delete` back to the
//! owner (`User` -> `Room` -> `User`). The delete compiles (the recursion is boxed) and the
//! owner a cascade already removed is deleted, not `NotFound`. SQLite always, Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §90 is `guide_cascade_page`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "g2_users")]
#[has_one(room: Room, foreign_key = landlord_id, dependent = delete)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model(table = "g2_rooms")]
#[belongs_to(landlord: User, foreign_key = landlord_id, dependent = delete)]
pub struct Room {
    pub id: Id<Room>,
    pub landlord_id: Id<User>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE g2_users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE g2_rooms (id INTEGER PRIMARY KEY AUTOINCREMENT, landlord_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS g2_rooms",
    "DROP TABLE IF EXISTS g2_users",
    "CREATE TABLE g2_users (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE g2_rooms (id bigserial PRIMARY KEY, landlord_id bigint NOT NULL)",
];

/// `landlord.destroy!` removes the room (`has_one dependent`), whose own `belongs_to
/// dependent` removes the landlord again; both are gone and nothing fails.
async fn guide_cascade_page(db: &Db) -> Result<()> {
    let landlord = User::new().name("Ada").create(db).await?;
    let room = Room::new().landlord_id(landlord.id).create(db).await?;
    landlord.clone().delete(db).await?;
    assert!(
        !User::query()
            .filter(User::id.eq(landlord.id))
            .exists(db)
            .await?
    );
    assert!(
        !Room::query()
            .filter(Room::id.eq(room.id))
            .exists(db)
            .await?
    );
    // A row that is not there and has no dependents is still `NotFound`.
    let again = room.delete(db).await;
    assert!(matches!(again, Err(Error::NotFound { .. })));
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    guide_cascade_page(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("g2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE g2_rooms", "DROP TABLE g2_users"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
