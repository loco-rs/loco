//! Dependent cascades that come back to their start: a `has_one` with
//! `dependent = delete` whose child has a `belongs_to` with `dependent = delete` back to
//! the owner (`User` -> `Room` -> `User`), and a `has_one` that points at itself both ways.
//! A delete in progress is remembered per call chain: a cascade that reaches the same
//! `(table, key)` again leaves it to the outer delete, so every hook runs once and a row
//! that is not there is still `NotFound`. SQLite always, Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §90 is `guide_cascade_page`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::atomic::{AtomicUsize, Ordering};

use loco_orm::prelude::*;
use loco_orm::raw;

static USER_HOOKS: AtomicUsize = AtomicUsize::new(0);
static ROOM_HOOKS: AtomicUsize = AtomicUsize::new(0);
/// The two dialect tests share the counters: one at a time.
static ONE_AT_A_TIME: scratch::Serial = scratch::Serial::new("g2_features_ONE_AT_A_TIME");

#[model(table_name = "g2_users", callbacks)]
#[has_one(room: Room, foreign_key = landlord_id, dependent = delete)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

impl Callbacks for User {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_destroy(|_| {
            USER_HOOKS.fetch_add(1, Ordering::SeqCst);
            Ok(())
        });
    }
}

#[model(table_name = "g2_rooms", callbacks)]
#[belongs_to(landlord: User, foreign_key = landlord_id, dependent = delete)]
pub struct Room {
    pub id: Id<Room>,
    pub landlord_id: Id<User>,
}

impl Callbacks for Room {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_destroy(|_| {
            ROOM_HOOKS.fetch_add(1, Ordering::SeqCst);
            Ok(())
        });
    }
}

/// Keeps a room from being deleted (a foreign key with no cascade).
#[model(table_name = "g2_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub room_id: Id<Room>,
}

/// Two rows that each `has_one` the other: `dependent` on both sides.
#[model(table_name = "g2_twins")]
#[has_one(other: Twin, foreign_key = other_id, dependent = delete)]
pub struct Twin {
    pub id: Id<Twin>,
    pub other_id: Option<Id<Twin>>,
}

/// A composite-key model walked in batches (`in_batches` / `find_each` over `(a, b)`).
#[model(table_name = "g2_pairs", primary_key = (a, b))]
pub struct Pair {
    pub a: i32,
    pub b: i64,
    pub label: String,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE g2_pairs (a INTEGER NOT NULL, b INTEGER NOT NULL, label TEXT NOT NULL, PRIMARY KEY (a, b))",
    "CREATE TABLE g2_users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE g2_rooms (id INTEGER PRIMARY KEY AUTOINCREMENT, landlord_id INTEGER NOT NULL)",
    "CREATE TABLE g2_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     room_id INTEGER NOT NULL REFERENCES g2_rooms(id))",
    "CREATE TABLE g2_twins (id INTEGER PRIMARY KEY AUTOINCREMENT, other_id INTEGER)",
];

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS g2_pairs",
    "CREATE TABLE g2_pairs (a integer NOT NULL, b bigint NOT NULL, label text NOT NULL, PRIMARY KEY (a, b))",
    "DROP TABLE IF EXISTS g2_notes",
    "DROP TABLE IF EXISTS g2_rooms",
    "DROP TABLE IF EXISTS g2_users",
    "DROP TABLE IF EXISTS g2_twins",
    "CREATE TABLE g2_users (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE g2_rooms (id bigserial PRIMARY KEY, landlord_id bigint NOT NULL)",
    "CREATE TABLE g2_notes (id bigserial PRIMARY KEY, room_id bigint NOT NULL REFERENCES g2_rooms(id))",
    "CREATE TABLE g2_twins (id bigserial PRIMARY KEY, other_id bigint)",
];

fn not_found(result: Result<()>) -> &'static str {
    match result {
        Err(Error::NotFound { model, .. }) => model,
        other => panic!("expected NotFound, got {other:?}"),
    }
}

async fn user_there(db: &Db, id: Id<User>) -> Result<bool> {
    User::query().filter(User::id.eq(id)).exists().on(db).await
}

async fn room_there(db: &Db, id: Id<Room>) -> Result<bool> {
    Room::query().filter(Room::id.eq(id)).exists().on(db).await
}

/// `landlord.destroy!` removes the room (`has_one dependent`), whose own `belongs_to
/// dependent` would remove the landlord again: it is left to the outer delete. Both are gone,
/// each hook ran once, a second delete is `NotFound`.
async fn guide_cascade_page(db: &Db) -> Result<()> {
    let landlord = User::new().set(User::name, "Ada").create().on(db).await?;
    let room = Room::new()
        .set(Room::landlord_id, landlord.id)
        .create()
        .on(db)
        .await?;
    let (users, rooms) = (
        USER_HOOKS.load(Ordering::SeqCst),
        ROOM_HOOKS.load(Ordering::SeqCst),
    );
    landlord.clone().destroy().on(db).await?;
    assert!(!user_there(db, landlord.id).await?);
    assert!(!room_there(db, room.id).await?);
    assert_eq!(USER_HOOKS.load(Ordering::SeqCst) - users, 1);
    assert_eq!(ROOM_HOOKS.load(Ordering::SeqCst) - rooms, 1);
    // The row is gone: deleting it again is `NotFound`, and so is a row never saved.
    assert_eq!(not_found(landlord.clone().destroy().on(db).await), "User");
    let never = User {
        id: Id::new(9_999_999),
        name: "Nobody".to_owned(),
    };
    assert_eq!(not_found(never.destroy().on(db).await), "User");
    assert_eq!(USER_HOOKS.load(Ordering::SeqCst) - users, 1);
    Ok(())
}

/// A cascade that fails rolls the whole delete back: the owner and the room remain.
async fn rollback_check(db: &Db) -> Result<()> {
    let landlord = User::new().set(User::name, "Grace").create().on(db).await?;
    let room = Room::new()
        .set(Room::landlord_id, landlord.id)
        .create()
        .on(db)
        .await?;
    Note::new()
        .set(Note::room_id, room.id)
        .create()
        .on(db)
        .await?;
    assert!(landlord.clone().destroy().on(db).await.is_err());
    assert!(user_there(db, landlord.id).await?);
    assert!(room_there(db, room.id).await?);
    Ok(())
}

/// Two rows that each `has_one` the other with `dependent`: the walk ends, both are deleted.
async fn twins_check(db: &Db) -> Result<()> {
    let first = Twin::new().create().on(db).await?;
    let second = Twin::new()
        .set(Twin::other_id, first.id)
        .create()
        .on(db)
        .await?;
    let first = first
        .change()
        .set(Twin::other_id, Some(second.id))
        .update()
        .on(db)
        .await?;
    first.clone().destroy().on(db).await?;
    let left = Twin::query()
        .filter(Cond::any_of([
            Twin::id.eq(first.id),
            Twin::id.eq(second.id),
        ]))
        .count()
        .on(db)
        .await?;
    assert_eq!(left, 0);
    Ok(())
}

/// `in_batches` over a composite key: the walk orders by every key column, and a batch's relation
/// reads its keys as `(a = ? AND b = ?) OR ..` (no row-value `IN` list on SQLite).
async fn batches_check(db: &Db) -> Result<()> {
    for (a, b) in [(1, 2), (1, 1), (2, 1)] {
        Pair::new()
            .set(Pair::a, a)
            .set(Pair::b, b)
            .set(Pair::label, "x")
            .create()
            .on(db)
            .await?;
    }
    let seen = std::cell::RefCell::new(Vec::new());
    Pair::query()
        .batch_size(2)
        .in_batches()
        .each(async |batch| {
            for pair in batch
                .relation()
                .order(Pair::a)
                .order(Pair::b)
                .all()
                .on(db)
                .await?
            {
                seen.borrow_mut().push((pair.a, pair.b));
            }
            Ok(())
        })
        .on(db)
        .await?;
    assert_eq!(seen.into_inner(), [(1, 1), (1, 2), (2, 1)]);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let _one = ONE_AT_A_TIME.lock().await;
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_cascade_page(db).await?;
    rollback_check(db).await?;
    twins_check(db).await?;
    Box::pin(batches_check(db)).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(every_check(&db, &SQLITE_DDL)).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("g2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, &POSTGRES_DDL)).await?;
    for statement in [
        "DROP TABLE g2_notes",
        "DROP TABLE g2_rooms",
        "DROP TABLE g2_users",
        "DROP TABLE g2_twins",
        "DROP TABLE g2_pairs",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
