//! Unit CD (D197): `counter_cache = column` on a `#[polymorphic]` field. Statement snapshots for
//! SQLite and Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL`
//! is set. `docs/guide/querying.md` §99 is `guide_morph_counter_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::count;
use loco_orm::Dialect;

/// `has_many :wheels, as: :wheelable`.
#[model(table_name = "cd_aircraft")]
#[has_many(wheels: Wheel, as = wheelable, counter_cache = wheels_count)]
pub struct Aircraft {
    pub id: Id<Aircraft>,
    #[column(default)]
    pub wheels_count: i32,
}

#[model(table_name = "cd_cars")]
pub struct Car {
    pub id: Id<Car>,
    pub wheels_count: Option<i32>,
}

/// `belongs_to :wheelable, polymorphic: true, counter_cache: true`: the count column is the one
/// both targets carry.
#[model(table_name = "cd_wheels")]
pub struct Wheel {
    pub id: Id<Wheel>,
    #[polymorphic(Aircraft, Car, counter_cache = wheels_count)]
    pub wheelable: WheelWheelable,
}

/// `Author`, `Post` and `Categorization` of `relation_test.rb`: the post joins its author and its
/// notes; a note joins its author again.
#[model(table_name = "cd_writers")]
#[has_many(authored: Note, foreign_key = writer_id, scope = |q| q.filter(Note::label.eq("a")))]
pub struct Writer {
    pub id: Id<Writer>,
}

#[model(table_name = "cd_entries")]
#[belongs_to(writer: Writer)]
#[has_many(notes: Note, foreign_key = entry_id)]
pub struct Entry {
    pub id: Id<Entry>,
    pub writer_id: Option<Id<Writer>>,
}

#[model(table_name = "cd_notes")]
#[belongs_to(writer: Writer)]
pub struct Note {
    pub id: Id<Note>,
    pub entry_id: Option<Id<Entry>>,
    pub writer_id: Option<Id<Writer>>,
    pub label: Option<String>,
}

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
#[track_caller]
fn same(got: [String; 2], expected: &str) {
    assert!(
        got[0] == expected && got[1] == expected,
        "sqlite:   {}\npostgres: {}\nwant:     {expected}",
        got[0],
        got[1]
    );
}

/// `Post.joins(:author, :categorizations).merge(Categorization.joins(:author))`: the second read
/// of `authors` is aliased `<table>_<source table>`.
#[test]
fn a_merged_join_to_a_table_already_read_is_aliased() {
    same(
        sql(|d| {
            Entry::query()
                .joins(Entry::writer)
                .joins(Entry::notes)
                .merge_joined(Note::query().joins(Note::writer))
                .select(Entry::id)
                .to_sql(d)
        }),
        r#"SELECT "cd_entries"."id" FROM "cd_entries" INNER JOIN "cd_writers" ON "cd_writers"."id" = "cd_entries"."writer_id" INNER JOIN "cd_notes" ON "cd_notes"."entry_id" = "cd_entries"."id" INNER JOIN "cd_writers" AS "cd_writers_cd_notes" ON "cd_writers_cd_notes"."id" = "cd_notes"."writer_id""#,
    );
    // A merged join with a relation scope: the scope goes to the alias with the join.
    let [s, p] = sql(|d| {
        Entry::query()
            .joins(Entry::writer)
            .joins(Entry::notes)
            .merge_joined(Writer::query().joins(Writer::authored))
            .select(Entry::id)
            .to_sql(d)
    });
    for text in [&s, &p] {
        assert!(
            text.contains(r#"INNER JOIN "cd_notes" AS "cd_notes_cd_writers" ON "cd_notes_cd_writers"."writer_id" = "cd_writers"."id" AND "cd_notes_cd_writers"."label" = "#),
            "{s}\n{p}"
        );
    }
    // A condition the merged query brings on the aliased table cannot be moved: refused.
    let [s, p] = sql(|d| {
        Entry::query()
            .joins(Entry::writer)
            .joins(Entry::notes)
            .merge_joined(
                Note::query()
                    .joins(Note::writer)
                    .filter(Writer::id.eq(Id::<Writer>::new(1))),
            )
            .select(Entry::id)
            .to_sql(d)
    });
    assert!(
        s.starts_with("error:") && p.starts_with("error:"),
        "{s} / {p}"
    );
}

/// `Post.all.merge(Post.from(..))` takes the merged query's `from`; another model's is not taken.
#[test]
fn a_merge_takes_the_from_of_the_merged_query() {
    let [s, p] = sql(|d| {
        Entry::query()
            .merge(Entry::query().from_query(Entry::query()))
            .select(Entry::id)
            .to_sql(d)
    });
    let expected = r#"SELECT "cd_entries"."id" FROM (SELECT "cd_entries"."id", "cd_entries"."writer_id" FROM "cd_entries") AS "cd_entries""#;
    assert!(s == expected && p == expected, "{s}\n{p}");
    // Another model's `from` is never taken (`merge_joined`).
    same(
        sql(|d| {
            Note::query()
                .joins(Note::writer)
                .merge_joined(Writer::query().from_query(Writer::query()))
                .select(Note::id)
                .to_sql(d)
        }),
        r#"SELECT "cd_notes"."id" FROM "cd_notes" INNER JOIN "cd_writers" ON "cd_writers"."id" = "cd_notes"."writer_id""#,
    );
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE cd_aircraft (id INTEGER PRIMARY KEY AUTOINCREMENT, wheels_count INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE cd_cars (id INTEGER PRIMARY KEY AUTOINCREMENT, wheels_count INTEGER)",
    "CREATE TABLE cd_wheels (id INTEGER PRIMARY KEY AUTOINCREMENT, wheelable_type TEXT NOT NULL, wheelable_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS cd_wheels",
    "DROP TABLE IF EXISTS cd_aircraft",
    "DROP TABLE IF EXISTS cd_cars",
    "CREATE TABLE cd_aircraft (id bigserial PRIMARY KEY, wheels_count integer NOT NULL DEFAULT 0)",
    "CREATE TABLE cd_cars (id bigserial PRIMARY KEY, wheels_count integer)",
    "CREATE TABLE cd_wheels (id bigserial PRIMARY KEY, wheelable_type text NOT NULL, wheelable_id bigint NOT NULL)",
];

/// The statements `body` sent.
async fn sent<F, Fut>(db: &Db, body: F) -> Vec<String>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    // The hook stays for the life of the pool: it logs only while `on` is set.
    let on = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&on);
    db.on_statement(move |event| {
        if flag.load(std::sync::atomic::Ordering::SeqCst) {
            hook.lock().unwrap().push(event.sql().to_owned());
        }
    });
    body().await.unwrap();
    on.store(false, std::sync::atomic::Ordering::SeqCst);

    log.lock().unwrap().clone()
}

fn p(dialect: Dialect, n: usize) -> String {
    match dialect {
        Dialect::Sqlite => "?".to_owned(),
        _ => format!("${n}"),
    }
}

/// `aircraft.wheels << Wheel.create!` and `wheel.destroy`, and a wheel moved to a car.
async fn guide_morph_counter_page(db: &Db) -> Result<()> {
    let aircraft = Aircraft::new().create().on(db).await?;
    let car = Car::new().create().on(db).await?;
    let wheel = Wheel::new()
        .set(Wheel::wheelable, WheelWheelable::from(aircraft.id))
        .create()
        .on(db)
        .await?;
    // Created: the aircraft's count is up by one; the car's is untouched (NULL).
    assert_eq!(Aircraft::find(aircraft.id).on(db).await?.wheels_count, 1);
    assert_eq!(Car::find(car.id).on(db).await?.wheels_count, None);
    // Moved to a car: the old target goes down, the new one up (a NULL column starts at 0).
    let wheel = wheel
        .change()
        .set(Wheel::wheelable, WheelWheelable::from(car.id))
        .update()
        .on(db)
        .await?;
    assert_eq!(Aircraft::find(aircraft.id).on(db).await?.wheels_count, 0);
    assert_eq!(Car::find(car.id).on(db).await?.wheels_count, Some(1));
    // A write that leaves the target alone moves nothing.
    let wheel = wheel.change().update().on(db).await?;
    assert_eq!(Car::find(car.id).on(db).await?.wheels_count, Some(1));
    // Deleted: down by one.
    wheel.destroy().on(db).await?;
    assert_eq!(Car::find(car.id).on(db).await?.wheels_count, Some(0));
    // `reset_counters`: counts the rows through the `has_many`.
    Wheel::new()
        .set(Wheel::wheelable, WheelWheelable::from(aircraft.id))
        .create()
        .on(db)
        .await?;
    Aircraft::counters([aircraft.id])
        .add(Aircraft::wheels_count, 5)
        .update()
        .on(db)
        .await?;
    Aircraft::counters([aircraft.id])
        .reset(Aircraft::wheels)
        .update()
        .on(db)
        .await?;
    assert_eq!(Aircraft::find(aircraft.id).on(db).await?.wheels_count, 1);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let dialect = db.dialect();
    let n = |i| p(dialect, i);
    let aircraft = Aircraft::new().create().on(db).await?;
    let car = Car::new().create().on(db).await?;

    // A create bumps the target it names: one INSERT, then one UPDATE on that table only, in one
    // transaction.
    let got = sent(db, || async {
        Wheel::new()
            .set(Wheel::wheelable, WheelWheelable::from(car.id))
            .create()
            .on(db)
            .await
            .map(|_| ())
    })
    .await;
    assert_eq!(got.len(), 4, "{got:?}");
    assert!(got[0].starts_with("BEGIN"), "{got:?}");
    assert!(got[1].starts_with(r#"INSERT INTO "cd_wheels""#), "{got:?}");
    assert_eq!(got[3], "COMMIT", "{got:?}");
    assert_eq!(
        got[2],
        format!(
            r#"UPDATE "cd_cars" SET "wheels_count" = COALESCE("cd_cars"."wheels_count", {}) + {} WHERE "cd_cars"."id" = {}"#,
            n(1),
            n(2),
            n(3)
        ),
        "{got:?}"
    );
    assert_eq!(Car::find(car.id).on(db).await?.wheels_count, Some(1));
    // The other target class is not named at all.
    assert_eq!(Aircraft::find(aircraft.id).on(db).await?.wheels_count, 0);
    // An aggregate-only select is one row even over an empty `IN`: it is sent and is `0`.
    // (`Query::sum` is `Option`: Rails' `sum` of nothing, `0`, is `unwrap_or(0)`; it sends nothing
    // over an empty set.)
    let none: [Id<Wheel>; 0] = [];
    let got = sent(db, || async {
        assert_eq!(
            Wheel::filter(Wheel::id.in_list(none))
                .select(count())
                .one()
                .on(db)
                .await?,
            0
        );
        Ok(())
    })
    .await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].starts_with(r#"SELECT COUNT(*) FROM "cd_wheels" WHERE "#),
        "{got:?}"
    );
    // `count`, `sum` (Rails `calculate`) and a column select send nothing.
    let got = sent(db, || async {
        assert_eq!(
            Wheel::filter(Wheel::id.in_list(none))
                .count()
                .on(db)
                .await?,
            0
        );
        assert_eq!(
            Car::filter(Car::id.in_list([] as [Id<Car>; 0]))
                .sum(Car::wheels_count)
                .on(db)
                .await?,
            Some(0)
        );
        assert!(Wheel::filter(Wheel::id.in_list(none))
            .select(Wheel::id)
            .first()
            .on(db)
            .await?
            .is_none());
        Ok(())
    })
    .await;
    assert!(got.is_empty(), "{got:?}");
    guide_morph_counter_page(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cd_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE cd_wheels",
        "DROP TABLE cd_aircraft",
        "DROP TABLE cd_cars",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
