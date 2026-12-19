//! Unit AW (D252): `HasOneOf::set_over`, a has_one writer for an owner that already holds its
//! target. Runs on SQLite always and on Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md`
//! §140 is `guide_example`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "aw_captains", callbacks)]
#[has_one(ship: Ship, foreign_key = captain_id)]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: Option<String>,
}

/// Rails keys a transaction's commit callbacks on class and id: a second model over the same
/// table is a different record.
static COMMITTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[model(table_name = "aw_captains", callbacks)]
pub struct Skipper {
    pub id: Id<Skipper>,
    pub name: Option<String>,
}

impl Callbacks for Skipper {
    fn after_commit(&self, _op: Op) {
        COMMITTED
            .lock()
            .unwrap()
            .push(format!("skipper {}", self.id));
    }
}

/// `has_many :marks, as: :markable, counter_cache: :marks_count` over a child whose
/// `belongs_to :markable, polymorphic: true, counter_cache: :marks_count` counts the same column.
#[model(table_name = "aw_posts")]
#[has_many(marks: Mark, as = markable, counter_cache = marks_count)]
pub struct Post {
    pub id: Id<Post>,
    #[column(default)]
    pub marks_count: Option<i32>,
}

#[model(table_name = "aw_marks")]
pub struct Mark {
    pub id: Id<Mark>,
    #[polymorphic(Post, counter_cache = marks_count)]
    pub markable: MarkMarkable,
}

/// `before_destroy { raise unless ship.nil? }`: the hook reads the captain's ship.
impl Callbacks for Captain {
    fn after_commit(&self, _op: Op) {
        COMMITTED
            .lock()
            .unwrap()
            .push(format!("captain {}", self.id));
    }

    async fn before_destroy_in<E: Executor>(&self, db: &E) -> Result<()> {
        if self.related(Captain::ship).exists().on(db).await? {
            return Err(Error::aborted::<Captain>(Op::Delete));
        }
        Ok(())
    }
}

#[model(table_name = "aw_ships")]
#[belongs_to(captain: Captain, foreign_key = captain_id)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

static SERIAL: scratch::Serial = scratch::Serial::new("aw_features_SERIAL");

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
        .set_over(Some(old), new)
        .on(db)
        .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    let _serial = SERIAL.lock().await;
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = Seen::on(db);
    let captain = Captain::new()
        .set(Captain::name, "Ahab")
        .create()
        .on(db)
        .await?;
    let old = captain
        .assoc(Captain::ship)
        .create(Ship::new().set(Ship::name, "old"))
        .on(db)
        .await?;
    let new = Ship::new().set(Ship::name, "new").create().on(db).await?;

    // The same ship held and assigned: nothing is sent.
    seen.take();
    let same = captain
        .assoc(Captain::ship)
        .set_over(Some(&old), &old)
        .on(db)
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
    assert_eq!(
        Ship::find(new.id).on(db).await?.captain_id,
        Some(captain.id)
    );
    // `Captain has_one :ship` without `dependent` nullifies the old ship's key.
    assert_eq!(Ship::find(old.id).on(db).await?.captain_id, None);

    // Loaded and empty: only the new ship is written.
    let other = Captain::new()
        .set(Captain::name, "Nemo")
        .create()
        .on(db)
        .await?;
    seen.take();
    let kept = Ship::new().set(Ship::name, "kept").create().on(db).await?;
    seen.take();
    other
        .assoc(Captain::ship)
        .set_over(None, &kept)
        .on(db)
        .await?;
    let sent = seen.take();
    assert!(
        sent.iter().all(|s| !s.starts_with("SELECT")),
        "no read when the held target is none: {sent:?}"
    );
    assert_eq!(Ship::find(kept.id).on(db).await?.captain_id, Some(other.id));

    // `before_destroy_in` reads through the delete's executor: a captain with a ship stays.
    let refused = other.clone().destroy().on(db).await;
    assert!(
        matches!(refused, Err(Error::NotDestroyed { .. })),
        "a captain with a ship is not deleted: {refused:?}"
    );
    assert_eq!(
        Captain::query()
            .filter(Captain::id.eq(other.id))
            .count()
            .on(db)
            .await?,
        1
    );
    // The hook sees rows written earlier in the same, uncommitted transaction.
    let undone = db
        .transaction(async |tx| {
            let pending = Captain::new()
                .set(Captain::name, "Pending")
                .create()
                .on(tx)
                .await?;
            Ship::new()
                .set(Ship::name, "pending ship")
                .set(Ship::captain_id, pending.id)
                .create()
                .on(tx)
                .await?;
            let refused = pending.clone().destroy().on(tx).await;
            assert!(
                matches!(refused, Err(Error::NotDestroyed { .. })),
                "the hook reads the uncommitted ship: {refused:?}"
            );
            assert_eq!(
                Captain::query()
                    .filter(Captain::id.eq(pending.id))
                    .count()
                    .on(tx)
                    .await?,
                1
            );
            // the block is rolled back: the probe leaves no row behind
            tx.set_rollback_only();
            Ok::<_, Error>(())
        })
        .await;
    undone?;
    assert_eq!(
        Captain::query()
            .filter(Captain::name.eq("Pending"))
            .count()
            .on(db)
            .await?,
        0
    );
    // Two models over one table: each keeps its own commit callback for the same id.
    COMMITTED.lock().unwrap().clear();
    let both = Captain::new()
        .set(Captain::name, "Both")
        .create()
        .on(db)
        .await?;
    COMMITTED.lock().unwrap().clear();
    db.transaction(async |tx| {
        Captain::find(both.id)
            .on(tx)
            .await?
            .change()
            .set(Captain::name, "one")
            .update()
            .on(tx)
            .await?;
        Skipper::find(Id::<Skipper>::new(both.id.get().to_owned()))
            .on(tx)
            .await?
            .change()
            .set(Skipper::name, "two")
            .update()
            .on(tx)
            .await?;
        Ok::<_, Error>(())
    })
    .await?;
    let mut fired = std::mem::take(&mut *COMMITTED.lock().unwrap());
    fired.sort();
    let id = both.id;
    assert_eq!(
        fired,
        vec![format!("captain {id}"), format!("skipper {id}")],
        "one commit callback per model, not per row"
    );
    // ... and one without goes.
    let lonely = Captain::new()
        .set(Captain::name, "Lonely")
        .create()
        .on(db)
        .await?;
    lonely.clone().destroy().on(db).await?;
    assert_eq!(
        Captain::query()
            .filter(Captain::id.eq(lonely.id))
            .count()
            .on(db)
            .await?,
        0
    );

    // A has_many counter and the child's polymorphic counter on one column count once.
    let post = Post::new().create().on(db).await?;
    post.assoc(Post::marks).create(Mark::new()).on(db).await?;
    assert_eq!(
        Post::find(post.id).on(db).await?.marks_count,
        Some(1),
        "has_many create counts once"
    );
    let direct = Mark::new()
        .set(Mark::markable, post.id)
        .create()
        .on(db)
        .await?;
    assert_eq!(
        Post::find(post.id).on(db).await?.marks_count,
        Some(2),
        "the child's own counter counts once"
    );
    direct.destroy().on(db).await?;
    assert_eq!(
        Post::find(post.id).on(db).await?.marks_count,
        Some(1),
        "destroy moves it once"
    );
    Ok(())
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE aw_captains (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE aw_ships (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, captain_id INTEGER)",
    "CREATE TABLE aw_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, marks_count INTEGER DEFAULT 0)",
    "CREATE TABLE aw_marks (id INTEGER PRIMARY KEY AUTOINCREMENT, markable_type TEXT NOT NULL, markable_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "CREATE TABLE aw_captains (id BIGSERIAL PRIMARY KEY, name TEXT)",
    "CREATE TABLE aw_ships (id BIGSERIAL PRIMARY KEY, name TEXT, captain_id BIGINT)",
    "CREATE TABLE aw_posts (id BIGSERIAL PRIMARY KEY, marks_count INTEGER DEFAULT 0)",
    "CREATE TABLE aw_marks (id BIGSERIAL PRIMARY KEY, markable_type TEXT NOT NULL, markable_id BIGINT NOT NULL)",
];

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("aw_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in [
        "DROP TABLE IF EXISTS aw_marks",
        "DROP TABLE IF EXISTS aw_posts",
        "DROP TABLE IF EXISTS aw_ships",
        "DROP TABLE IF EXISTS aw_captains",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE aw_marks",
        "DROP TABLE aw_posts",
        "DROP TABLE aw_ships",
        "DROP TABLE aw_captains",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
