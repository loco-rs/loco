//! Unit HM (D201): an `unscope` / `rewhere` inside a relation scope acts on the target's default
//! scope (Rails `has_many :all_bulbs, -> { unscope(where: :name) }`). Statement snapshots for
//! SQLite and Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL`
//! is set. `docs/guide/querying.md` §104 is `guide_unscope_relation_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Clause;
use loco_orm::Dialect;

fn defaulty(q: Query<Bulb>) -> Query<Bulb> {
    q.filter(Bulb::name.eq("defaulty"))
}

/// `Car`: `has_many :bulbs`, and the three relations that read past the default scope of `Bulb`.
#[model(table_name = "hm_cars")]
#[has_many(bulbs: Bulb, foreign_key = car_id)]
#[has_many(all_bulbs: Bulb, foreign_key = car_id, scope = |q| q.unscope(Bulb::name))]
#[has_many(other_bulbs: Bulb, foreign_key = car_id, scope = |q| q.unscope(Bulb::name).filter(Bulb::name.eq("other")))]
#[has_many(old_bulbs: Bulb, foreign_key = car_id, scope = |q| q.rewhere(Bulb::name.eq("old")))]
#[has_many(bare_bulbs: Bulb, foreign_key = car_id, scope = |q| q.unscope(Clause::Where))]
pub struct Car {
    pub id: Id<Car>,
}

/// `Bulb`: `default_scope { where(name: "defaulty") }`.
#[model(table_name = "hm_bulbs", default_scope = defaulty)]
#[belongs_to(car: Car)]
pub struct Bulb {
    pub id: Id<Bulb>,
    pub car_id: Option<Id<Car>>,
    pub name: Option<String>,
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
    let mut n = 0;
    let numbered: String = expected
        .chars()
        .map(|c| {
            if c == '?' {
                n += 1;
                format!("${n}")
            } else {
                c.to_string()
            }
        })
        .collect();
    assert!(
        got[0] == expected && got[1] == numbered,
        "sqlite:   {}\npostgres: {}\nwant:     {expected}\n          {numbered}",
        got[0],
        got[1]
    );
}

#[test]
fn an_unscope_in_a_relation_scope_drops_the_default_scope_condition() {
    let car = Car { id: Id::new(1) };
    same(
        sql(|d| car.related(Car::bulbs).to_sql(d)),
        // Rails: the target's default scope, then the owner's key (D246).
        r#"SELECT "hm_bulbs"."id", "hm_bulbs"."car_id", "hm_bulbs"."name" FROM "hm_bulbs" WHERE "hm_bulbs"."name" = ? AND "hm_bulbs"."car_id" = ?"#,
    );
    same(
        sql(|d| car.related(Car::all_bulbs).to_sql(d)),
        r#"SELECT "hm_bulbs"."id", "hm_bulbs"."car_id", "hm_bulbs"."name" FROM "hm_bulbs" WHERE "hm_bulbs"."car_id" = ?"#,
    );
    same(
        sql(|d| car.related(Car::other_bulbs).to_sql(d)),
        r#"SELECT "hm_bulbs"."id", "hm_bulbs"."car_id", "hm_bulbs"."name" FROM "hm_bulbs" WHERE "hm_bulbs"."car_id" = ? AND "hm_bulbs"."name" = ?"#,
    );
    // `unscope(where: ..)` (every condition) keeps the owner key: it is the link, not the scope.
    same(
        sql(|d| car.related(Car::bare_bulbs).to_sql(d)),
        r#"SELECT "hm_bulbs"."id", "hm_bulbs"."car_id", "hm_bulbs"."name" FROM "hm_bulbs" WHERE "hm_bulbs"."car_id" = ?"#,
    );
    // A join reads the same scope: the default scope's condition is in the `ON` of `bulbs`, not of
    // `all_bulbs`.
    same(
        sql(|d| Car::query().joins(Car::all_bulbs).select(Car::id).to_sql(d)),
        r#"SELECT "hm_cars"."id" FROM "hm_cars" INNER JOIN "hm_bulbs" ON "hm_bulbs"."car_id" = "hm_cars"."id""#,
    );
    same(
        sql(|d| Car::query().joins(Car::bulbs).select(Car::id).to_sql(d)),
        r#"SELECT "hm_cars"."id" FROM "hm_cars" INNER JOIN "hm_bulbs" ON "hm_bulbs"."car_id" = "hm_cars"."id" AND "hm_bulbs"."name" = ?"#,
    );
    same(
        sql(|d| car.related(Car::old_bulbs).to_sql(d)),
        r#"SELECT "hm_bulbs"."id", "hm_bulbs"."car_id", "hm_bulbs"."name" FROM "hm_bulbs" WHERE "hm_bulbs"."car_id" = ? AND "hm_bulbs"."name" = ?"#,
    );
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE hm_cars (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE hm_bulbs (id INTEGER PRIMARY KEY AUTOINCREMENT, car_id INTEGER, name TEXT)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS hm_bulbs",
    "DROP TABLE IF EXISTS hm_cars",
    "CREATE TABLE hm_cars (id bigserial PRIMARY KEY)",
    "CREATE TABLE hm_bulbs (id bigserial PRIMARY KEY, car_id bigint, name text)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let car = Car::new().create().on(db).await?;
    let one = Bulb::new()
        .set(Bulb::car_id, car.id)
        .set(Bulb::name, "defaulty")
        .create()
        .on(db)
        .await?;
    let two = Bulb::new()
        .set(Bulb::car_id, car.id)
        .set(Bulb::name, "other")
        .create()
        .on(db)
        .await?;
    let three = Bulb::new()
        .set(Bulb::car_id, car.id)
        .set(Bulb::name, "old")
        .create()
        .on(db)
        .await?;
    let ids = |rows: Vec<Bulb>| rows.into_iter().map(|l| l.id).collect::<Vec<_>>();
    assert_eq!(
        ids(car
            .related(Car::bulbs)
            .order(Bulb::id.asc())
            .all()
            .on(db)
            .await?),
        [one.id]
    );
    assert_eq!(
        ids(car
            .related(Car::all_bulbs)
            .order(Bulb::id.asc())
            .all()
            .on(db)
            .await?),
        [one.id, two.id, three.id]
    );
    assert_eq!(
        ids(car.related(Car::other_bulbs).all().on(db).await?),
        [two.id]
    );
    assert_eq!(
        ids(car.related(Car::old_bulbs).all().on(db).await?),
        [three.id]
    );
    assert_eq!(
        ids(car
            .related(Car::bare_bulbs)
            .order(Bulb::id.asc())
            .all()
            .on(db)
            .await?),
        [one.id, two.id, three.id]
    );
    // A preload reads the same scope.
    let loaded = Car::query()
        .includes(Car::all_bulbs)
        .filter(Car::id.eq(car.id))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(loaded.all_bulbs().len(), 3);
    guide_unscope_relation_page(db).await
}

/// The guide's §104 example.
async fn guide_unscope_relation_page(db: &Db) -> Result<()> {
    let car = Car::query().first().on(db).await?.unwrap();
    // `-> { unscope(where: :name) }` reads every bulb, past the model's default scope.
    let all = car.related(Car::all_bulbs).count().on(db).await?;
    assert_eq!(all, 3);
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
        eprintln!("hm_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE hm_bulbs", "DROP TABLE hm_cars"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
