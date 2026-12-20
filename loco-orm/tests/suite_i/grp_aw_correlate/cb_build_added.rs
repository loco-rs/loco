//! `build_added` / `discard_built` and the join relation's add callbacks (D460, unit CB):
//! the callbacks see a new record, nothing is written; a through `create` fires the join
//! relation's callbacks around the join insert. Runs on SQLite always and Postgres when
//! `ORM_PG_URL` is set. Rails: `collection.build` and `collection.delete` of a built record.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Member, Owner};
use std::sync::Mutex;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// `LOG` is one per process: the two dialect runs take turns so neither reads the other's entries.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn note(entry: &str) {
    LOG.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(entry.to_owned());
}

fn take() -> Vec<String> {
    std::mem::take(
        &mut *LOG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

const fn kind<T>(member: &Member<'_, T>) -> &'static str {
    if member.stored().is_some() {
        "stored"
    } else {
        "new"
    }
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn before_add(_: Owner<'_, Shop>, m: Member<'_, Item>) -> Result<()> {
    note(&format!("before_add:{}", kind(&m)));
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn after_add(_: Owner<'_, Shop>, m: Member<'_, Item>) -> Result<()> {
    note(&format!("after_add:{}", kind(&m)));
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn before_remove(_: Owner<'_, Shop>, m: Member<'_, Item>) -> Result<()> {
    note(&format!("before_remove:{}", kind(&m)));
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn after_remove(_: Owner<'_, Shop>, m: Member<'_, Item>) -> Result<()> {
    note(&format!("after_remove:{}", kind(&m)));
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn good_hook(_: Owner<'_, Shop>, m: Member<'_, Good>) -> Result<()> {
    note(&format!("good:{}", kind(&m)));
    Ok(())
}
#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn join_added(_: Owner<'_, Shop>, m: Member<'_, Stocking>) -> Result<()> {
    note(&format!("join_after_add:{}", kind(&m)));
    Ok(())
}

#[model(table_name = "cb_shops")]
#[has_many(items: Item, before_add = before_add, after_add = after_add,
           before_remove = before_remove, after_remove = after_remove)]
#[has_many(stockings: Stocking, after_add = join_added)]
#[has_many(goods: Good, through = stockings, source = good, before_add = good_hook,
           after_remove = good_hook)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "cb_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "cb_goods")]
pub struct Good {
    pub id: Id<Good>,
    pub name: String,
}

#[model(table_name = "cb_stockings")]
#[belongs_to(shop: Shop)]
#[belongs_to(good: Good)]
pub struct Stocking {
    pub id: Id<Stocking>,
    pub shop_id: Id<Shop>,
    pub good_id: Id<Good>,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE cb_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE cb_items (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER NOT NULL, name TEXT NOT NULL)",
    "CREATE TABLE cb_goods (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE cb_stockings (id INTEGER PRIMARY KEY AUTOINCREMENT, shop_id INTEGER NOT NULL, good_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS cb_stockings",
    "DROP TABLE IF EXISTS cb_goods",
    "DROP TABLE IF EXISTS cb_items",
    "DROP TABLE IF EXISTS cb_shops",
    "CREATE TABLE cb_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE cb_items (id bigserial PRIMARY KEY, shop_id bigint NOT NULL, name text NOT NULL)",
    "CREATE TABLE cb_goods (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE cb_stockings (id bigserial PRIMARY KEY, shop_id bigint NOT NULL, good_id bigint NOT NULL)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let shop = Shop::new().set(Shop::name, "North").create().on(db).await?;
    take();

    // build_added: both add callbacks, as a new record, and no row.
    let built = shop
        .assoc(Shop::items)
        .build_added(Item::new().set(Item::name, "Tea"))?;
    assert_eq!(take(), ["before_add:new", "after_add:new"]);
    assert_eq!(Item::query().count().on(db).await?, 0);

    drop(built);

    // A through build_added / discard_built: the same, as a new record, and no row.
    let built = shop
        .assoc(Shop::goods)
        .build_added(Good::new().set(Good::name, "Cup"))?;
    shop.assoc(Shop::goods).discard_built(&built)?;
    assert_eq!(take(), ["good:new", "good:new"]);
    assert_eq!(Good::query().count().on(db).await?, 0);

    // A through create fires the join relation's after_add (the join row, new) around its insert.
    let good = shop
        .assoc(Shop::goods)
        .create(Good::new().set(Good::name, "Mug"))
        .on(db)
        .await?;
    assert_eq!(good.name, "Mug");
    assert_eq!(take(), ["good:new", "join_after_add:new"]);
    assert_eq!(Stocking::query().count().on(db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let _turn = TURN.lock().await;
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let _turn = TURN.lock().await;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cb_build_added: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for table in ["cb_stockings", "cb_goods", "cb_items", "cb_shops"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
