//! An explicit lock version (`expect_lock_version`), `touch` on a `#[polymorphic]`,
//! and managed timestamps already set when `before_create` runs. Runs on SQLite always and on
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §91 is `guide_lt_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, FixedClock};

async fn connect(url: &str) -> Result<Db> {
    let at = "2026-01-01T00:00:00Z".parse().unwrap();
    Db::connect_with(ConnectOptions::new(url).clock(FixedClock(at))).await
}

#[model(table_name = "lt_cars")]
pub struct Car {
    pub id: Id<Car>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

#[model(table_name = "lt_toys")]
pub struct Toy {
    pub id: Id<Toy>,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `belongs_to :wheelable, polymorphic: true, touch: true`.
#[model(table_name = "lt_wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    #[polymorphic(Car, Toy, touch)]
    pub wheelable: WheelWheelable,
}

/// `has_many :items, dependent: :destroy` over a shelf with a counter and a lock.
#[model(table_name = "lt_shelves")]
#[has_many(items: Item, foreign_key = shelf_id, dependent = delete)]
pub struct Shelf {
    pub id: Id<Shelf>,
    #[column(default)]
    pub items_count: i32,
    #[lock_version]
    pub lock_version: i32,
}

/// `belongs_to :shelf, counter_cache: true`.
#[model(table_name = "lt_items")]
#[belongs_to(shelf: Shelf, foreign_key = shelf_id, counter_cache = items_count)]
pub struct Item {
    pub id: Id<Item>,
    pub shelf_id: Id<Shelf>,
}

/// `before_create { self.born_at = created_at }`.
#[model(table_name = "lt_people", callbacks)]
pub struct Person {
    pub id: Id<Person>,
    pub born_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
}

impl Callbacks for Person {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        let created_at = new.get(Self::created_at);
        if let Some(created_at) = created_at {
            new.set(Self::born_at, created_at);
        }
        Ok(())
    }
}

const SQLITE_DDL: [&str; 6] = [
    "CREATE TABLE lt_shelves (id INTEGER PRIMARY KEY AUTOINCREMENT, items_count INTEGER NOT NULL DEFAULT 0, lock_version INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE lt_items (id INTEGER PRIMARY KEY AUTOINCREMENT, shelf_id INTEGER NOT NULL)",
    "CREATE TABLE lt_cars (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, lock_version INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL DEFAULT '2000-01-01 00:00:00')",
    "CREATE TABLE lt_toys (id INTEGER PRIMARY KEY AUTOINCREMENT, updated_at TEXT NOT NULL DEFAULT '2000-01-01 00:00:00')",
    "CREATE TABLE lt_wheels (id INTEGER PRIMARY KEY AUTOINCREMENT, wheelable_type TEXT NOT NULL, wheelable_id INTEGER NOT NULL)",
    "CREATE TABLE lt_people (id INTEGER PRIMARY KEY AUTOINCREMENT, born_at TEXT, created_at TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 12] = [
    "DROP TABLE IF EXISTS lt_items",
    "DROP TABLE IF EXISTS lt_shelves",
    "CREATE TABLE lt_shelves (id bigserial PRIMARY KEY, items_count integer NOT NULL DEFAULT 0, lock_version integer NOT NULL DEFAULT 0)",
    "CREATE TABLE lt_items (id bigserial PRIMARY KEY, shelf_id bigint NOT NULL)",
    "DROP TABLE IF EXISTS lt_wheels",
    "DROP TABLE IF EXISTS lt_cars",
    "DROP TABLE IF EXISTS lt_toys",
    "DROP TABLE IF EXISTS lt_people",
    "CREATE TABLE lt_cars (id bigserial PRIMARY KEY, name text NOT NULL, lock_version integer NOT NULL DEFAULT 0, updated_at timestamp NOT NULL DEFAULT '2000-01-01 00:00:00')",
    "CREATE TABLE lt_toys (id bigserial PRIMARY KEY, updated_at timestamp NOT NULL DEFAULT '2000-01-01 00:00:00')",
    "CREATE TABLE lt_wheels (id bigserial PRIMARY KEY, wheelable_type text NOT NULL, wheelable_id bigint NOT NULL)",
    "CREATE TABLE lt_people (id bigserial PRIMARY KEY, born_at timestamp, created_at timestamp NOT NULL)",
];

async fn guide_lt_page(db: &Db) -> Result<()> {
    let clock = "2026-01-01T00:00:00".parse::<NaiveDateTime>().unwrap();
    let before = "2000-01-01T00:00:00".parse::<NaiveDateTime>().unwrap();
    let car_id = db
        .transaction(async |tx| {
            // `car.lock_version = 42; car.save`: the row holds 0, so the write is stale.
            let car = Car::new().set(Car::name, "honda").create().on(tx).await?;
            let stale = car
                .clone()
                .change()
                .set(Car::name, "zyke")
                .expect_lock_version(42)
                .update()
                .on(tx)
                .await
                .unwrap_err();
            assert_eq!(stale.label(), "stale");
            // The version the row does hold writes, and moves it up by one.
            let written = car
                .change()
                .set(Car::name, "zyke")
                .expect_lock_version(0)
                .update()
                .on(tx)
                .await?;
            assert_eq!((written.name.as_str(), written.lock_version), ("zyke", 1));

            // An out-of-range version is one no row holds.
            let wide = written
                .clone()
                .change()
                .set(Car::name, "zyke")
                .expect_lock_version(i64::from(i32::MAX) + 1)
                .update()
                .on(tx)
                .await
                .unwrap_err();
            assert_eq!(wide.label(), "stale");

            // Another version than the record's is a change, and alone it is written.
            let assigned = written.change().expect_lock_version(42);
            assert_eq!(assigned.attribute(Car::lock_version), Some(42));
            assert_eq!(assigned.attribute_was(Car::lock_version), Some(1));
            assert!(assigned.will_save_change_to(Car::lock_version));
            let alone = assigned.clone().update().on(tx).await.unwrap_err();
            assert_eq!(alone.label(), "stale");
            let cleared = assigned.clone().clear_changes();
            assert!(!cleared.has_changes_to_save());
            assert_eq!(cleared.attribute(Car::lock_version), Some(42));
            let restored = assigned.restore(Car::lock_version);
            assert!(!restored.has_changes_to_save());
            assert_eq!(restored.attribute(Car::lock_version), Some(1));
            assert_eq!(restored.update().on(tx).await?.lock_version, 1);
            let same = written.change().expect_lock_version(1);
            assert!(!same.will_save_change_to(Car::lock_version));
            assert_eq!(same.update().on(tx).await?.lock_version, 1);

            Ok::<_, Error>(written.id)
        })
        .await?;

    // `belongs_to :wheelable, polymorphic: true, touch: true`. Rails queues the touch with
    // `touch_later` and sends it before the commit, so each scenario is its own
    // transaction and the stamps are read once it has committed. Each touch starts from a
    // stamp the clock did not write, so a stamp equal to the clock is the touch's.
    let past = "2000-01-01 00:00:00";
    let reset = async || -> Result<()> {
        raw::execute(&format!("UPDATE lt_cars SET updated_at = '{past}'"))
            .run()
            .on(db)
            .await?;
        raw::execute(&format!("UPDATE lt_toys SET updated_at = '{past}'"))
            .run()
            .on(db)
            .await?;
        Ok(())
    };
    let toy = db
        .transaction(async |tx| Toy::new().create().on(tx).await)
        .await?;
    reset().await?;
    assert_eq!(Car::find(car_id).on(db).await?.updated_at, before);
    let wheel = db
        .transaction(async |tx| {
            Wheel::new()
                .set(Wheel::wheelable, WheelWheelable::from(car_id))
                .create()
                .on(tx)
                .await
        })
        .await?;
    assert_eq!(Car::find(car_id).on(db).await?.updated_at, clock);
    assert_eq!(Toy::find(toy.id).on(db).await?.updated_at, before);

    // Moving to another class touches the old target and the new one.
    reset().await?;
    let wheel = db
        .transaction(async |tx| {
            wheel
                .clone()
                .change()
                .set(Wheel::wheelable, WheelWheelable::from(toy.id))
                .update()
                .on(tx)
                .await
        })
        .await?;
    assert_eq!(Car::find(car_id).on(db).await?.updated_at, clock);
    assert_eq!(Toy::find(toy.id).on(db).await?.updated_at, clock);

    // A delete touches its target too (Rails touches on destroy).
    reset().await?;
    db.transaction(async |tx| wheel.clone().destroy().on(tx).await)
        .await?;
    assert_eq!(Toy::find(toy.id).on(db).await?.updated_at, clock);
    assert_eq!(Car::find(car_id).on(db).await?.updated_at, before);

    db.transaction(async |tx| {
        // A counter cache moves the parent's lock version up and down.
        let shelf = Shelf::new().create().on(tx).await?;
        let item = Item::new()
            .set(Item::shelf_id, shelf.id)
            .create()
            .on(tx)
            .await?;
        let shelf = shelf.reload().on(tx).await?;
        assert_eq!((shelf.items_count, shelf.lock_version), (1, 1));
        item.destroy().on(tx).await?;
        let shelf = shelf.reload().on(tx).await?;
        assert_eq!((shelf.items_count, shelf.lock_version), (0, 2));

        // A parent deleted with its dependents is not stale for their counts down.
        let owner = Shelf::new().create().on(tx).await?;
        Item::new()
            .set(Item::shelf_id, owner.id)
            .create()
            .on(tx)
            .await?;
        let owner = owner.reload().on(tx).await?;
        assert_eq!(owner.lock_version, 1);
        owner.destroy().on(tx).await?;

        // The managed timestamps are set when `before_create` runs.
        let person = Person::new().create().on(tx).await?;
        assert_eq!(person.born_at, Some(person.created_at));
        assert_eq!(person.created_at, clock);
        Ok::<_, Error>(())
    })
    .await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_lt_page(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("lt_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_lt_page(&db).await
}
