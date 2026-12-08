//! Unit AW (D252): `HasOneOf::set_over`, a has_one writer for an owner that already holds its
//! target. Runs on SQLite always and on Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md`
//! §140 is `guide_example`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "aw_captains", callbacks)]
#[has_one(ship: Ship, foreign_key = captain_id)]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: Option<String>,
}

/// `before_destroy { raise unless ship.nil? }`: the hook reads the captain's ship.
impl Callbacks for Captain {
    async fn before_delete_in<E: Executor>(&self, db: &E) -> Result<()> {
        if self.related(Captain::ship).exists(db).await? {
            return Err(Error::aborted::<Captain>(Op::Delete));
        }
        Ok(())
    }
}

#[model(table = "aw_ships")]
#[belongs_to(captain: Captain, foreign_key = captain_id)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<String>>>);

impl Seen {
    fn on(db: &Db) -> Self {
        let seen = Self::default();
        let sink = seen.0.clone();
        db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
        seen
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// `captain.ship = new_ship` while the captain holds `old`: no read of the current ship.
async fn guide_example(captain: &Captain, old: &Ship, new: &Ship, db: &Db) -> Result<Ship> {
    captain
        .assoc(Captain::ship)
        .set_over(Some(old), new, db)
        .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let _serial = SERIAL.lock().await;
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let seen = Seen::on(db);
    let captain = Captain::new().name("Ahab").create(db).await?;
    let old = captain
        .assoc(Captain::ship)
        .create(Ship::new().name("old"), db)
        .await?;
    let new = Ship::new().name("new").create(db).await?;

    // The same ship held and assigned: nothing is sent.
    seen.take();
    let same = captain
        .assoc(Captain::ship)
        .set_over(Some(&old), &old, db)
        .await?;
    assert_eq!(same.id, old.id);
    assert!(
        seen.take().is_empty(),
        "assigning the held target sends no statement"
    );

    // Another ship: no SELECT of the current one, the old is released and the new saved.
    let stored = guide_example(&captain, &old, &new, db).await?;
    let sent = seen.take();
    assert!(
        sent.iter().all(|s| !s.starts_with("SELECT")),
        "no read of the held target: {sent:?}"
    );
    assert_eq!(stored.id, new.id);
    assert_eq!(Ship::find(new.id, db).await?.captain_id, Some(captain.id));
    // `Captain has_one :ship` without `dependent` nullifies the old ship's key.
    assert_eq!(Ship::find(old.id, db).await?.captain_id, None);

    // Loaded and empty: only the new ship is written.
    let other = Captain::new().name("Nemo").create(db).await?;
    seen.take();
    let kept = Ship::new().name("kept").create(db).await?;
    seen.take();
    other.assoc(Captain::ship).set_over(None, &kept, db).await?;
    let sent = seen.take();
    assert!(
        sent.iter().all(|s| !s.starts_with("SELECT")),
        "no read when the held target is none: {sent:?}"
    );
    assert_eq!(Ship::find(kept.id, db).await?.captain_id, Some(other.id));

    // `before_delete_in` reads through the delete's executor: a captain with a ship stays.
    let refused = other.clone().delete(db).await;
    assert!(
        matches!(refused, Err(Error::Aborted { .. })),
        "a captain with a ship is not deleted: {refused:?}"
    );
    assert_eq!(
        Captain::query()
            .filter(Captain::id.eq(other.id))
            .count(db)
            .await?,
        1
    );
    // The hook sees rows written earlier in the same, uncommitted transaction.
    let undone = db.transaction(async |tx| {
        let pending = Captain::new().name("Pending").create(tx).await?;
        Ship::new().name("pending ship").captain_id(pending.id).create(tx).await?;
        let refused = pending.clone().delete(tx).await;
        assert!(
            matches!(refused, Err(Error::Aborted { .. })),
            "the hook reads the uncommitted ship: {refused:?}"
        );
        assert_eq!(
            Captain::query().filter(Captain::id.eq(pending.id)).count(tx).await?,
            1
        );
        // the block is rolled back: the probe leaves no row behind
        tx.set_rollback_only();
        Ok::<_, Error>(())
    })
    .await;
    undone?;
    assert_eq!(Captain::query().filter(Captain::name.eq("Pending")).count(db).await?, 0);
    // ... and one without goes.
    let lonely = Captain::new().name("Lonely").create(db).await?;
    lonely.clone().delete(db).await?;
    assert_eq!(
        Captain::query()
            .filter(Captain::id.eq(lonely.id))
            .count(db)
            .await?,
        0
    );
    Ok(())
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE aw_captains (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE aw_ships (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, captain_id INTEGER)",
];

const POSTGRES_DDL: [&str; 2] = [
    "CREATE TABLE aw_captains (id BIGSERIAL PRIMARY KEY, name TEXT)",
    "CREATE TABLE aw_ships (id BIGSERIAL PRIMARY KEY, name TEXT, captain_id BIGINT)",
];

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("aw_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in [
        "DROP TABLE IF EXISTS aw_ships",
        "DROP TABLE IF EXISTS aw_captains",
    ] {
        raw::execute(statement).run(&db).await?;
    }
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE aw_ships", "DROP TABLE aw_captains"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
