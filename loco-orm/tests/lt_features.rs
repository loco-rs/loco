//! Unit LT (D189): an explicit lock version (`expect_lock_version`), `touch` on a `#[morph_to]`,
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

#[model(table = "lt_cars")]
pub struct Car {
    pub id: Id<Car>,
    pub name: String,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

#[model(table = "lt_toys")]
pub struct Toy {
    pub id: Id<Toy>,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `belongs_to :wheelable, polymorphic: true, touch: true`.
#[model(table = "lt_wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    #[morph_to(Car, Toy, touch)]
    pub wheelable: WheelWheelable,
}

/// `before_create { self.born_at = created_at }`.
#[model(table = "lt_people", callbacks)]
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

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE lt_cars (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, lock_version INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL DEFAULT '2000-01-01 00:00:00')",
    "CREATE TABLE lt_toys (id INTEGER PRIMARY KEY AUTOINCREMENT, updated_at TEXT NOT NULL DEFAULT '2000-01-01 00:00:00')",
    "CREATE TABLE lt_wheels (id INTEGER PRIMARY KEY AUTOINCREMENT, wheelable_type TEXT NOT NULL, wheelable_id INTEGER NOT NULL)",
    "CREATE TABLE lt_people (id INTEGER PRIMARY KEY AUTOINCREMENT, born_at TEXT, created_at TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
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
    db.transaction(async |tx| {
        // `car.lock_version = 42; car.save`: the row holds 0, so the write is stale.
        let car = Car::new().name("honda").create(tx).await?;
        let stale = car
            .clone()
            .change()
            .name("zyke")
            .expect_lock_version(42)
            .update(tx)
            .await
            .unwrap_err();
        assert_eq!(stale.label(), "stale");
        // The version the row does hold writes, and moves it up by one.
        let written = car
            .change()
            .name("zyke")
            .expect_lock_version(0)
            .update(tx)
            .await?;
        assert_eq!((written.name.as_str(), written.lock_version), ("zyke", 1));

        // `belongs_to :wheelable, polymorphic: true, touch: true`: a create touches its target,
        // and moving to another class touches the old target and the new one.
        let toy = Toy::new().create(tx).await?;
        let wheel = Wheel::new()
            .wheelable(WheelWheelable::from(written.id))
            .create(tx)
            .await?;
        assert_eq!(Car::find(written.id, tx).await?.updated_at, clock);
        raw::execute("UPDATE lt_cars SET updated_at = '2000-01-01 00:00:00'").run(tx).await?;
        wheel
            .change()
            .wheelable(WheelWheelable::from(toy.id))
            .update(tx)
            .await?;
        assert_eq!(Car::find(written.id, tx).await?.updated_at, clock);
        assert_eq!(Toy::find(toy.id, tx).await?.updated_at, clock);

        // The managed timestamps are set when `before_create` runs.
        let person = Person::new().create(tx).await?;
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
        raw::execute(statement).run(&db).await?;
    }
    guide_lt_page(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("lt_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run(&db).await?;
    }
    guide_lt_page(&db).await
}
