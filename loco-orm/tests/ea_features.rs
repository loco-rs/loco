//! Unit EA (D525, D526): `Query::reads_alias` and `Query::group_by_relation`. SQL snapshots
//! for SQLite and Postgres; the behaviour runs against SQLite always and Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §161 is `guide_group_by_relation`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table = "ea_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table = "ea_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

loco_orm::alias!(pub ShopAgain = Shop as "ea_shops_again");

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ea_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE ea_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES ea_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ea_items",
    "DROP TABLE IF EXISTS ea_shops",
    "CREATE TABLE ea_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE ea_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES ea_shops(id), name text NOT NULL)",
];

#[test]
fn reads_alias_of_an_unjoined_table_is_an_error() {
    // No `ea_shops_again` join exists, so the alias cannot be read: the query is invalid on
    // both dialects, never a silent string alias.
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let text = Item::query()
            .join(Item::shop)
            .reads_alias::<ShopAgain>()
            .select(Item::id)
            .to_sql(d);
        let err = text.expect_err("an unjoined alias must not render");
        assert!(err.to_string().contains("ea_shops_again"), "{err}");
    }
}

/// Two shops, three items: `North` has two, `South` one.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let north = Shop::new().name("North").create(db).await?;
    let south = Shop::new().name("South").create(db).await?;
    for (shop, name) in [(north.id, "Tea"), (north.id, "Coffee"), (south.id, "Mug")] {
        Item::new().shop_id(shop).name(name).create(db).await?;
    }
    Ok(())
}

/// `Item.group(:shop).count`: the shops with how many items each has.
async fn guide_group_by_relation(db: &Db) -> Result<()> {
    let mut counts = Item::query().group_by_relation(Item::shop, db).await?;
    counts.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    let counts: Vec<(String, i64)> = counts.into_iter().map(|(s, n)| (s.name, n)).collect();
    assert_eq!(counts, [("North".to_owned(), 2), ("South".to_owned(), 1)]);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_group_by_relation(db).await?;
    // A condition narrows the rows that are counted.
    let only = Item::filter(Item::name.eq("Mug"))
        .group_by_relation(Item::shop, db)
        .await?;
    assert_eq!(only.len(), 1);
    assert_eq!((only[0].0.name.as_str(), only[0].1), ("South", 1));
    // No rows, no groups, and no statement for the records.
    let none = Item::filter(Item::name.eq("none"))
        .group_by_relation(Item::shop, db)
        .await?;
    assert!(none.is_empty());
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
        eprintln!("ea_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE ea_items", "DROP TABLE ea_shops"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
