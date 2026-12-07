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
use loco_orm::Dialect;

fn defaulty(q: Query<Lamp>) -> Query<Lamp> {
    q.filter(Lamp::name.eq("defaulty"))
}

/// `Car`: `has_many :bulbs`, and the three relations that read past the default scope of `Bulb`.
#[model(table = "hm_cars")]
#[has_many(lamps: Lamp, foreign_key = car_id)]
#[has_many(all_lamps: Lamp, foreign_key = car_id, scope = |q| q.unscope(Lamp::name))]
#[has_many(other_lamps: Lamp, foreign_key = car_id, scope = |q| q.unscope(Lamp::name).filter(Lamp::name.eq("other")))]
#[has_many(old_lamps: Lamp, foreign_key = car_id, scope = |q| q.rewhere(Lamp::name.eq("old")))]
pub struct Cart {
    pub id: Id<Cart>,
}

/// `Bulb`: `default_scope { where(name: "defaulty") }`.
#[model(table = "hm_lamps", default_scope = defaulty)]
#[belongs_to(car: Cart)]
pub struct Lamp {
    pub id: Id<Lamp>,
    pub car_id: Option<Id<Cart>>,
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
    let car = Cart { id: Id::new(1) };
    same(
        sql(|d| car.related(Cart::lamps).to_sql(d)),
        r#"SELECT "hm_lamps"."id", "hm_lamps"."car_id", "hm_lamps"."name" FROM "hm_lamps" WHERE "hm_lamps"."car_id" = ? AND "hm_lamps"."name" = ?"#,
    );
    same(
        sql(|d| car.related(Cart::all_lamps).to_sql(d)),
        r#"SELECT "hm_lamps"."id", "hm_lamps"."car_id", "hm_lamps"."name" FROM "hm_lamps" WHERE "hm_lamps"."car_id" = ?"#,
    );
    same(
        sql(|d| car.related(Cart::other_lamps).to_sql(d)),
        r#"SELECT "hm_lamps"."id", "hm_lamps"."car_id", "hm_lamps"."name" FROM "hm_lamps" WHERE "hm_lamps"."car_id" = ? AND "hm_lamps"."name" = ?"#,
    );
    same(
        sql(|d| car.related(Cart::old_lamps).to_sql(d)),
        r#"SELECT "hm_lamps"."id", "hm_lamps"."car_id", "hm_lamps"."name" FROM "hm_lamps" WHERE "hm_lamps"."car_id" = ? AND "hm_lamps"."name" = ?"#,
    );
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE hm_cars (id INTEGER PRIMARY KEY AUTOINCREMENT)",
    "CREATE TABLE hm_lamps (id INTEGER PRIMARY KEY AUTOINCREMENT, car_id INTEGER, name TEXT)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS hm_lamps",
    "DROP TABLE IF EXISTS hm_cars",
    "CREATE TABLE hm_cars (id bigserial PRIMARY KEY)",
    "CREATE TABLE hm_lamps (id bigserial PRIMARY KEY, car_id bigint, name text)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let car = Cart::new().create(db).await?;
    let one = Lamp::new()
        .car_id(car.id)
        .name("defaulty")
        .create(db)
        .await?;
    let two = Lamp::new().car_id(car.id).name("other").create(db).await?;
    let three = Lamp::new().car_id(car.id).name("old").create(db).await?;
    let ids = |rows: Vec<Lamp>| rows.into_iter().map(|l| l.id).collect::<Vec<_>>();
    assert_eq!(
        ids(car
            .related(Cart::lamps)
            .order_by(Lamp::id.asc())
            .all(db)
            .await?),
        [one.id]
    );
    assert_eq!(
        ids(car
            .related(Cart::all_lamps)
            .order_by(Lamp::id.asc())
            .all(db)
            .await?),
        [one.id, two.id, three.id]
    );
    assert_eq!(ids(car.related(Cart::other_lamps).all(db).await?), [two.id]);
    assert_eq!(ids(car.related(Cart::old_lamps).all(db).await?), [three.id]);
    // A preload reads the same scope.
    let loaded = Cart::query()
        .with(Cart::all_lamps)
        .filter(Cart::id.eq(car.id))
        .first(db)
        .await?
        .unwrap();
    assert_eq!(loaded.all_lamps().len(), 3);
    guide_unscope_relation_page(db).await
}

/// The guide's §104 example.
async fn guide_unscope_relation_page(db: &Db) -> Result<()> {
    let car = Cart::query().first(db).await?.unwrap();
    // `-> { unscope(where: :name) }` reads every bulb, past the model's default scope.
    let all = car.related(Cart::all_lamps).count(db).await?;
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
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("hm_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE hm_lamps", "DROP TABLE hm_cars"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
