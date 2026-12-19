//! Query fixes of unit Q5 (D92): the join `ON` clause is written the way Rails writes it
//! (target column first), and `exists` over a distinct, offset query counts whole rows.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §39 is `guide_exists_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "q5_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "q5_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE q5_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE q5_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES q5_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS q5_items",
    "DROP TABLE IF EXISTS q5_shops",
    "CREATE TABLE q5_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE q5_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES q5_shops(id), name text NOT NULL)",
];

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
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn join_on_is_target_first() {
    // Rails: `Item.joins(:shop)` is `ON "shops"."id" = "items"."shop_id"`, and
    // `Shop.left_joins(:items)` is `ON "items"."shop_id" = "shops"."id"`.
    snap(
        "belongs_to join",
        |d| Item::query().joins(Item::shop).select(Item::id).to_sql(d),
        r#"SELECT "q5_items"."id" FROM "q5_items" INNER JOIN "q5_shops" ON "q5_shops"."id" = "q5_items"."shop_id""#,
        r#"SELECT "q5_items"."id" FROM "q5_items" INNER JOIN "q5_shops" ON "q5_shops"."id" = "q5_items"."shop_id""#,
    );
    snap(
        "has_many left join",
        |d| {
            Shop::query()
                .left_joins(Shop::items)
                .select(Shop::id)
                .to_sql(d)
        },
        r#"SELECT "q5_shops"."id" FROM "q5_shops" LEFT OUTER JOIN "q5_items" ON "q5_items"."shop_id" = "q5_shops"."id""#,
        r#"SELECT "q5_shops"."id" FROM "q5_shops" LEFT OUTER JOIN "q5_items" ON "q5_items"."shop_id" = "q5_shops"."id""#,
    );
}

/// Two shops, three items: `North` has two, `South` one.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new().set(Shop::name, "South").create().on(db).await?;
    for (shop, name) in [(north.id, "Tea"), (north.id, "Coffee"), (south.id, "Mug")] {
        Item::new()
            .set(Item::shop_id, shop)
            .set(Item::name, name)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// `Shop.left_joins(:items).distinct`: three joined rows, two distinct shops.
async fn guide_exists_page(db: &Db) -> Result<()> {
    let shops = || Shop::query().left_joins(Shop::items).distinct();
    assert!(shops().offset(1).exists().on(db).await?);
    assert!(!shops().offset(2).exists().on(db).await?);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_exists_page(db).await?;
    // Without `distinct` the joined rows are counted: three, so the third is there.
    let joined = || Shop::query().left_joins(Shop::items);
    assert!(joined().offset(2).exists().on(db).await?);
    assert!(!joined().offset(3).exists().on(db).await?);
    // The join reads the same rows whichever side it starts from.
    let tea = Item::query()
        .joins(Item::shop)
        .filter(Shop::name.eq("North"))
        .count()
        .on(db)
        .await?;
    assert_eq!(tea, 2);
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
        eprintln!("q5_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE q5_items", "DROP TABLE q5_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
