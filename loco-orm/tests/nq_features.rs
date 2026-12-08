//! Unit NQ (D264): a graph being built is readable before the save. `Graph::targets(rel)`
//! answers the records attached under a relation as typed drafts (never a model value, D93):
//! the columns a new record will be written with, or a stored record queued for destruction.
//! The behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set;
//! `docs/guide/querying.md` §145 is `guide_targets_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::{Destroy, Graph};
use loco_orm::raw;

#[model(table = "nq_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table = "nq_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE nq_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE)",
    "CREATE TABLE nq_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES nq_shops(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS nq_items",
    "DROP TABLE IF EXISTS nq_shops",
    "CREATE TABLE nq_shops (id bigserial PRIMARY KEY, name text NOT NULL UNIQUE)",
    "CREATE TABLE nq_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES nq_shops(id), name text NOT NULL)",
];

/// `shop = Shop.new(name: "North"); shop.items.build(name: "Tea"); shop.items.build(name: "Mug")`,
/// then read `shop.items` before `save`.
async fn guide_targets_page(db: &Db) -> Result<()> {
    let graph = Graph::create(Shop::new().name("North"))
        .has_many(Shop::items, Item::new().name("Tea"))
        .has_many(Shop::items, Item::new().name("Mug"));
    let names: Vec<_> = graph.targets(Shop::items).iter().map(|t| t.get(Item::name)).collect();
    assert_eq!(names, [Some("Tea".to_owned()), Some("Mug".to_owned())]);
    assert!(graph.targets(Shop::items).iter().all(|t| t.is_new() && !t.marked_for_destruction()));
    let shop = graph.save(db).await?;
    assert_eq!(shop.related(Shop::items).count(db).await?, 2);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    guide_targets_page(db).await?;

    // A stored item queued for destruction is a target that is not new and is marked.
    let shop = Shop::new().name("South").create(db).await?;
    let mug = Item::new().shop_id(shop.id).name("Mug").create(db).await?;
    let graph = Graph::of(&shop)
        .has_many(Shop::items, Item::new().name("Cup"))
        .has_many(Shop::items, Destroy(mug));
    let targets = graph.targets(Shop::items);
    assert_eq!(targets.len(), 2);
    assert_eq!(graph.attached(Shop::items), 2);
    assert!(targets[0].is_new());
    assert_eq!(targets[0].get(Item::name), Some("Cup".to_owned()));
    assert!(!targets[0].marked_for_destruction());
    assert!(!targets[1].is_new());
    assert!(targets[1].marked_for_destruction());
    assert_eq!(targets[1].get(Item::name), None);

    // Another relation's targets are not listed, and nothing was written by reading.
    assert!(Graph::of(&shop).targets(Shop::items).is_empty());
    assert_eq!(shop.related(Shop::items).count(db).await?, 1);

    // A `belongs_to` parent attached to a new child is a target of the child's graph.
    let child = Graph::create(Item::new().name("Spoon")).belongs_to(Item::shop, Shop::new().name("East"));
    assert_eq!(child.attached(Item::shop), 1);
    let parents = child.targets(Item::shop);
    assert_eq!(parents.len(), 1);
    assert!(parents[0].is_new());
    assert_eq!(parents[0].get(Shop::name), Some("East".to_owned()));

    // A failed `save_ref` keeps the graph; once the clash is gone, a second one writes it.
    let clash = Shop::new().name("Dup").create(db).await?;
    let retry = Graph::create(Shop::new().name("Dup")).has_many(Shop::items, Item::new().name("Fork"));
    assert!(retry.save_ref(db).await.is_err());
    assert_eq!(retry.targets(Shop::items).len(), 1);
    clash.delete(db).await?;
    let saved = retry.save_ref(db).await?;
    assert_eq!(saved.related(Shop::items).count(db).await?, 1);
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
        eprintln!("nq_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE nq_items", "DROP TABLE nq_shops"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
