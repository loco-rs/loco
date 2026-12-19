//! Association scopes of unit K1 (D121): a relation scope may `limit` and `offset` the rows
//! one owner reaches, and `scope_with = |q, owner| ..` reads the owner (Rails
//! `has_many :x, -> { limit(1) }` and `->(owner) { .. }`). Both are read through
//! `record.related(..)`; a join, `includes` or `exists` over such a relation is `Unsupported` (a scope
//! that only joins is read by every consumer since D214).
//! SQL snapshots for SQLite and Postgres; the behaviour runs on SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §57 is `guide_scopes`.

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

#[model(table_name = "k1_shops")]
#[has_many(items: Item, foreign_key = shop_id)]
#[has_many(top_item: Item, foreign_key = shop_id, scope = |q| q.order(Item::name).limit(1))]
#[has_many(second_item: Item, foreign_key = shop_id, scope = |q| q.order(Item::name).limit(1).offset(1))]
#[has_many(north_items: Item, foreign_key = shop_id, scope = |q| q.joins(Item::shop).filter(Shop::name.eq("North")))]
#[has_many(own_items: Item, foreign_key = shop_id,
    scope_with = |q, shop| q.filter(Item::name.like(format!("{}%", shop.name))))]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "k1_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE k1_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE k1_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES k1_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS k1_items",
    "DROP TABLE IF EXISTS k1_shops",
    "CREATE TABLE k1_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE k1_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES k1_shops(id), name text NOT NULL)",
];

fn shop(id: i64) -> Shop {
    Shop {
        id: Id::new(id),
        name: "North".to_owned(),
    }
}

#[track_caller]
fn snap(name: &str, build: impl Fn(Dialect) -> Result<String>, sqlite: &str, postgres: &str) {
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    });
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn limit_and_owner_scope_sql() {
    let north = shop(1);
    snap(
        "limit",
        |d| north.related(Shop::top_item).to_sql(d),
        r#"SELECT "k1_items"."id", "k1_items"."shop_id", "k1_items"."name" FROM "k1_items" WHERE "k1_items"."shop_id" = ? ORDER BY "k1_items"."name" ASC LIMIT ?"#,
        r#"SELECT "k1_items"."id", "k1_items"."shop_id", "k1_items"."name" FROM "k1_items" WHERE "k1_items"."shop_id" = $1 ORDER BY "k1_items"."name" ASC LIMIT $2"#,
    );
    snap(
        "offset",
        |d| north.related(Shop::second_item).to_sql(d),
        r#"SELECT "k1_items"."id", "k1_items"."shop_id", "k1_items"."name" FROM "k1_items" WHERE "k1_items"."shop_id" = ? ORDER BY "k1_items"."name" ASC LIMIT ? OFFSET ?"#,
        r#"SELECT "k1_items"."id", "k1_items"."shop_id", "k1_items"."name" FROM "k1_items" WHERE "k1_items"."shop_id" = $1 ORDER BY "k1_items"."name" ASC LIMIT $2 OFFSET $3"#,
    );
    snap(
        "owner scope",
        |d| north.related(Shop::own_items).to_sql(d),
        r#"SELECT "k1_items"."id", "k1_items"."shop_id", "k1_items"."name" FROM "k1_items" WHERE "k1_items"."shop_id" = ? AND "k1_items"."name" LIKE ?"#,
        r#"SELECT "k1_items"."id", "k1_items"."shop_id", "k1_items"."name" FROM "k1_items" WHERE "k1_items"."shop_id" = $1 AND "k1_items"."name" LIKE $2"#,
    );
}

#[test]
fn join_scope_sql() {
    snap(
        "join scope",
        |d| shop(1).related(Shop::north_items).to_sql(d),
        r#"SELECT "k1_items"."id", "k1_items"."shop_id", "k1_items"."name" FROM "k1_items" INNER JOIN "k1_shops" ON "k1_shops"."id" = "k1_items"."shop_id" WHERE "k1_items"."shop_id" = ? AND "k1_shops"."name" = ?"#,
        r#"SELECT "k1_items"."id", "k1_items"."shop_id", "k1_items"."name" FROM "k1_items" INNER JOIN "k1_shops" ON "k1_shops"."id" = "k1_items"."shop_id" WHERE "k1_items"."shop_id" = $1 AND "k1_shops"."name" = $2"#,
    );
}

/// A scope that joins the table the statement reads (D214): Rails' alias `shops_k1_items`.
#[test]
fn a_scope_join_over_the_source_table_is_aliased() {
    snap(
        "aliased scope join",
        |d| {
            Shop::query()
                .joins(Shop::north_items)
                .select(Shop::id)
                .to_sql(d)
        },
        r#"SELECT "k1_shops"."id" FROM "k1_shops" INNER JOIN "k1_items" ON "k1_items"."shop_id" = "k1_shops"."id" INNER JOIN "k1_shops" AS "shops_k1_items" ON "shops_k1_items"."id" = "k1_items"."shop_id" AND "k1_shops"."name" = ?"#,
        r#"SELECT "k1_shops"."id" FROM "k1_shops" INNER JOIN "k1_items" ON "k1_items"."shop_id" = "k1_shops"."id" INNER JOIN "k1_shops" AS "shops_k1_items" ON "shops_k1_items"."id" = "k1_items"."shop_id" AND "k1_shops"."name" = $1"#,
    );
}

#[test]
fn owner_only_relations_refuse_join_and_exists() {
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        for text in [
            Shop::query()
                .joins(Shop::top_item)
                .select(Shop::id)
                .to_sql(d),
            Shop::query()
                .joins(Shop::own_items)
                .select(Shop::id)
                .to_sql(d),
            Shop::query()
                .filter(Shop::own_items.exists())
                .select(Shop::id)
                .to_sql(d),
        ] {
            assert!(text.is_err(), "{text:?}");
        }
    }
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new().set(Shop::name, "South").create().on(db).await?;
    for (shop, name) in [
        (north.id, "North Tea"),
        (north.id, "Coffee"),
        (north.id, "Biscuit"),
        (south.id, "South Mug"),
    ] {
        Item::new()
            .set(Item::shop_id, shop)
            .set(Item::name, name)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// Rails `firm.limited_clients` and `->(author) { where(.. author.name ..) }`.
async fn guide_scopes(db: &Db) -> Result<()> {
    let north = Shop::query().order(Shop::id).first().on(db).await?.unwrap();
    let top = north.related(Shop::top_item).all().on(db).await?;
    assert_eq!(
        top.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        ["Biscuit"]
    );
    assert_eq!(north.related(Shop::top_item).count().on(db).await?, 1);
    let second = north.related(Shop::second_item).all().on(db).await?;
    assert_eq!(
        second.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        ["Coffee"]
    );
    // The limit is the relation's; the call site may replace it, as `limit(nil)`.
    assert_eq!(north.related(Shop::items).count().on(db).await?, 3);
    let own = north.related(Shop::own_items).all().on(db).await?;
    assert_eq!(
        own.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(),
        ["North Tea"]
    );
    // A scope that joins (Rails `-> { joins(:shop).where(..) }`) is read the same way.
    assert_eq!(north.related(Shop::north_items).count().on(db).await?, 3);
    let south = Shop::query()
        .filter(Shop::name.eq("South"))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(south.related(Shop::own_items).count().on(db).await?, 1);
    assert_eq!(south.related(Shop::north_items).count().on(db).await?, 0);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    guide_scopes(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("k1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_scopes(&db).await?;
    for statement in ["DROP TABLE k1_items", "DROP TABLE k1_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
