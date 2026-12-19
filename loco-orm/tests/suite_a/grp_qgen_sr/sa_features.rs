//! Unit SA (D220): loco-orm rejects what Rails rejects. The rejections that must not compile
//! are probes in `tests/ui/sa_*.rs`; this file runs what stays valid next to them, on SQLite
//! and (with `ORM_PG_URL`) Postgres: a keyless model read in an order it names, a through
//! writer over a `belongs_to` source, an upsert that copies or sets (never both), a
//! `has_many` whose foreign key is a renamed column of the target.
//! `docs/guide/querying.md` §120 is `guide_sa_page`.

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

/// No key and no implicit order: `Edge.all.first` has no order to fall back on.
#[model(table_name = "sa_edges", primary_key = none)]
pub struct Edge {
    pub source_id: i64,
    pub sink_id: i64,
}

#[model(table_name = "sa_owners")]
#[has_many(links: Link)]
#[has_many(tags: Tag, through = links)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table_name = "sa_links")]
#[belongs_to(owner: Owner)]
#[belongs_to(tag: Tag)]
pub struct Link {
    pub id: Id<Link>,
    pub owner_id: Id<Owner>,
    pub tag_id: Id<Tag>,
}

#[model(table_name = "sa_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub label: String,
}

#[model(table_name = "sa_books")]
pub struct Book {
    pub id: Id<Book>,
    pub isbn: String,
    pub name: String,
    pub hits: i64,
}

#[model(table_name = "sa_shops")]
#[has_many(items: Item, foreign_key = shop_ref)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "sa_items")]
pub struct Item {
    pub id: Id<Item>,
    /// The column is `shop_id`; the field is `shop_ref`.
    #[column(name = "shop_id")]
    pub shop_ref: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 6] = [
    "CREATE TABLE sa_edges (source_id INTEGER NOT NULL, sink_id INTEGER NOT NULL)",
    "CREATE TABLE sa_owners (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE sa_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL)",
    "CREATE TABLE sa_links (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     owner_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
    "CREATE TABLE sa_books (id INTEGER PRIMARY KEY AUTOINCREMENT, isbn TEXT NOT NULL UNIQUE, \
     name TEXT NOT NULL, hits INTEGER NOT NULL)",
    "CREATE TABLE sa_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
];
const SQLITE_ITEMS: &str = "CREATE TABLE sa_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL, name TEXT NOT NULL)";

const POSTGRES_DDL: [&str; 14] = [
    "DROP TABLE IF EXISTS sa_items",
    "DROP TABLE IF EXISTS sa_shops",
    "DROP TABLE IF EXISTS sa_books",
    "DROP TABLE IF EXISTS sa_links",
    "DROP TABLE IF EXISTS sa_tags",
    "DROP TABLE IF EXISTS sa_owners",
    "DROP TABLE IF EXISTS sa_edges",
    "CREATE TABLE sa_edges (source_id bigint NOT NULL, sink_id bigint NOT NULL)",
    "CREATE TABLE sa_owners (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE sa_tags (id bigserial PRIMARY KEY, label text NOT NULL)",
    "CREATE TABLE sa_links (id bigserial PRIMARY KEY, owner_id bigint NOT NULL, tag_id bigint NOT NULL)",
    "CREATE TABLE sa_books (id bigserial PRIMARY KEY, isbn text NOT NULL UNIQUE, \
     name text NOT NULL, hits bigint NOT NULL)",
    "CREATE TABLE sa_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE sa_items (id bigserial PRIMARY KEY, shop_id bigint NOT NULL, name text NOT NULL)",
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
fn foreign_key_is_the_targets_database_column() {
    // `foreign_key = shop_ref` is a field of the target; the join reads its column, `shop_id`.
    snap(
        "has_many over a renamed column",
        |d| {
            Shop::query()
                .left_joins(Shop::items)
                .select(Shop::id)
                .to_sql(d)
        },
        r#"SELECT "sa_shops"."id" FROM "sa_shops" LEFT OUTER JOIN "sa_items" ON "sa_items"."shop_id" = "sa_shops"."id""#,
        r#"SELECT "sa_shops"."id" FROM "sa_shops" LEFT OUTER JOIN "sa_items" ON "sa_items"."shop_id" = "sa_shops"."id""#,
    );
}

/// `Edge.order(:source_id).first` and `.last`: the order is an argument of a keyless read.
async fn guide_keyless_page(db: &Db) -> Result<()> {
    for (source, sink) in [(3, 1), (1, 2), (2, 3)] {
        Edge::new()
            .set(Edge::source_id, source)
            .set(Edge::sink_id, sink)
            .create()
            .on(db)
            .await?;
    }
    let first = Edge::query().first_in_order(Edge::source_id).on(db).await?;
    assert_eq!(first.map(|e| (e.source_id, e.sink_id)), Some((1, 2)));
    let last = Edge::query().last_in_order(Edge::source_id).on(db).await?;
    assert_eq!(last.map(|e| (e.source_id, e.sink_id)), Some((3, 1)));
    // A filter before the order still applies; the order is added to the query's own.
    let filtered = Edge::filter(Edge::source_id.gt(1))
        .first_in_order(Edge::sink_id.desc())
        .on(db)
        .await?;
    assert_eq!(filtered.map(|e| (e.source_id, e.sink_id)), Some((2, 3)));
    Ok(())
}

/// A through over a `belongs_to` source writes: `owner.tags << tag`.
async fn guide_through_page(db: &Db) -> Result<()> {
    let owner = Owner::new().set(Owner::name, "o").create().on(db).await?;
    let red = Tag::new().set(Tag::label, "red").create().on(db).await?;
    owner.assoc(Owner::tags).push(&red).on(db).await?;
    let blue = owner
        .assoc(Owner::tags)
        .create(Tag::new().set(Tag::label, "blue"))
        .on(db)
        .await?;
    let mut labels: Vec<String> = Owner::query()
        .includes(Owner::tags)
        .sole()
        .on(db)
        .await?
        .tags()
        .iter()
        .map(|t| t.label.clone())
        .collect();
    labels.sort();
    assert_eq!(labels, ["blue", "red"]);
    owner.assoc(Owner::tags).delete(&blue).on(db).await?;
    assert_eq!(Link::query().count().on(db).await?, 1);
    Ok(())
}

/// An upsert copies the named columns or runs assignments, never both.
async fn guide_upsert_page(db: &Db) -> Result<()> {
    let row = |isbn: &str, name: &str, hits: i64| {
        Book::new()
            .set(Book::isbn, isbn)
            .set(Book::name, name)
            .set(Book::hits, hits)
    };
    row("a", "first", 1).create().on(db).await?;
    // `update_only:`: only `name` follows the proposed row.
    Book::upsert(row("a", "second", 10))
        .on_conflict(Book::isbn)
        .update(Book::name)
        .run()
        .on(db)
        .await?;
    let book = Book::filter(Book::isbn.eq("a")).sole().on(db).await?;
    assert_eq!((book.name.as_str(), book.hits), ("second", 1));
    // `on_duplicate:`: `hits` accumulates, `name` is not touched.
    Book::upsert(row("a", "third", 10))
        .on_conflict(Book::isbn)
        .set(Book::hits, Book::hits + loco_orm::excluded(Book::hits))
        .run()
        .on(db)
        .await?;
    let book = Book::filter(Book::isbn.eq("a")).sole().on(db).await?;
    assert_eq!((book.name.as_str(), book.hits), ("second", 11));
    // `update` may be called again and adds columns.
    Book::upsert(row("a", "fourth", 20))
        .on_conflict(Book::isbn)
        .update(Book::name)
        .update(Book::hits)
        .run()
        .on(db)
        .await?;
    let book = Book::filter(Book::isbn.eq("a")).sole().on(db).await?;
    assert_eq!((book.name.as_str(), book.hits), ("fourth", 20));
    // The target must be the key or a unique index: `name` is neither. Nothing is sent.
    let loose = Book::upsert(row("b", "x", 1))
        .on_conflict(Book::name)
        .update(Book::hits)
        .run()
        .on(db)
        .await;
    assert!(
        matches!(&loose, Err(Error::Configuration(m)) if m == "No unique index found for name"),
        "{loose:?}"
    );
    assert_eq!(Book::query().count().on(db).await?, 1);
    // The primary key is a target too, and so is a unique constraint (`isbn`).
    Book::upsert(row("c", "key", 1))
        .on_conflict(Book::id)
        .update(Book::name)
        .run()
        .on(db)
        .await?;
    Book::upsert(row("a", "fifth", 1))
        .on_conflict(Book::isbn)
        .ignore()
        .run()
        .on(db)
        .await?;
    Ok(())
}

/// The foreign key `shop_ref` is the column `shop_id`: the children are found by it.
async fn guide_foreign_key_page(db: &Db) -> Result<()> {
    let shop = Shop::new().set(Shop::name, "s").create().on(db).await?;
    Item::new()
        .set(Item::shop_ref, shop.id)
        .set(Item::name, "i")
        .create()
        .on(db)
        .await?;
    let found = Shop::query().includes(Shop::items).sole().on(db).await?;
    assert_eq!(found.items().len(), 1);
    assert_eq!(
        Shop::query()
            .includes(Shop::items)
            .all()
            .on(db)
            .await?
            .len(),
        1
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_sa_page(db).await
}

async fn guide_sa_page(db: &Db) -> Result<()> {
    guide_keyless_page(db).await?;
    guide_through_page(db).await?;
    guide_upsert_page(db).await?;
    guide_foreign_key_page(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let mut ddl: Vec<&str> = SQLITE_DDL.to_vec();
    ddl.push(SQLITE_ITEMS);
    every_check(&db, &ddl).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sa_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for table in [
        "sa_items",
        "sa_shops",
        "sa_books",
        "sa_links",
        "sa_tags",
        "sa_owners",
        "sa_edges",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
