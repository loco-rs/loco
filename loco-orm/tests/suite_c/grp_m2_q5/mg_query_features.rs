//! Select-list features of unit MG (D458): `Query::narrow_select` (a scope that narrows the select
//! list), `Query::reselect`, and `Select::merge_select`. SQL snapshots for SQLite and Postgres; the
//! behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md`
//! §169 is `guide_narrowed_scope`.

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

#[model(table_name = "mg_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "mg_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE mg_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE mg_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES mg_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS mg_items",
    "DROP TABLE IF EXISTS mg_shops",
    "CREATE TABLE mg_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE mg_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES mg_shops(id), name text NOT NULL)",
];

/// A scope that narrows the select list, as `default_scope { select(:name) }` does.
fn names_only(q: Query<Shop>) -> Query<Shop> {
    q.narrow_select(Shop::name)
}

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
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
fn select_list_sql() {
    let both = r#"SELECT "mg_shops"."name", "mg_shops"."id" FROM "mg_shops""#;
    snap(
        "select appends to a narrowed list",
        |d| names_only(Shop::query()).select(Shop::id).to_sql(d),
        both,
        both,
    );
    let one = r#"SELECT "mg_shops"."id" FROM "mg_shops""#;
    snap(
        "reselect replaces it",
        |d| names_only(Shop::query()).reselect(Shop::id).to_sql(d),
        one,
        one,
    );
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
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
    guide_narrowed_scope(db).await?;
    // `merge_select`: the pair of both lists, the other query's conditions merged.
    let rows = Shop::query()
        .joins(Shop::items)
        .select(Shop::name)
        .merge_select(
            Item::query()
                .filter(Item::name.eq("Mug"))
                .select(Item::name),
        )
        .all()
        .on(db)
        .await?;
    assert_eq!(rows, vec![("South".to_owned(), "Mug".to_owned())]);
    Ok(())
}

/// `Shop.default_scope { select(:name) }`: records are not readable, the column is.
async fn guide_narrowed_scope(db: &Db) -> Result<()> {
    assert!(names_only(Shop::query()).all().on(db).await.is_err());
    let names = names_only(Shop::query())
        .select(Shop::id)
        .order(Shop::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(names.len(), 2);
    assert_eq!(names_only(Shop::query()).count().on(db).await?, 2);
    let ids = names_only(Shop::query())
        .reselect(Shop::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(ids.len(), 2);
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
        eprintln!("mg_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE mg_items", "DROP TABLE mg_shops"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
