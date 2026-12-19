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
use loco_orm::raw;
use loco_orm::{Destroy, Graph};

#[model(table_name = "nq_shops")]
#[has_many(items: Item)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "nq_items")]
#[belongs_to(shop: Shop)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "nq_posts")]
#[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(people: Person, through = readers, source = person)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "nq_people")]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
}

#[model(table_name = "nq_readers")]
#[belongs_to(post: Post)]
#[belongs_to(person: Person)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Id<Post>,
    pub person_id: Id<Person>,
}

#[model(table_name = "nq_customers")]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: String,
}

#[model(table_name = "nq_orders")]
#[belongs_to(billing: Customer, foreign_key = billing_id)]
#[belongs_to(shipping: Customer, foreign_key = shipping_id)]
pub struct Order {
    pub id: Id<Order>,
    pub billing_id: Option<Id<Customer>>,
    pub shipping_id: Option<Id<Customer>>,
}

const SQLITE_DDL: [&str; 7] = [
    "CREATE TABLE nq_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL UNIQUE)",
    "CREATE TABLE nq_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES nq_shops(id), name TEXT NOT NULL)",
    "CREATE TABLE nq_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    "CREATE TABLE nq_people (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE nq_readers (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, person_id INTEGER NOT NULL)",
    "CREATE TABLE nq_customers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE nq_orders (id INTEGER PRIMARY KEY AUTOINCREMENT, billing_id INTEGER, shipping_id INTEGER)",
];

const POSTGRES_DDL: [&str; 14] = [
    "DROP TABLE IF EXISTS nq_orders",
    "DROP TABLE IF EXISTS nq_customers",
    "DROP TABLE IF EXISTS nq_readers",
    "DROP TABLE IF EXISTS nq_people",
    "DROP TABLE IF EXISTS nq_posts",
    "DROP TABLE IF EXISTS nq_items",
    "DROP TABLE IF EXISTS nq_shops",
    "CREATE TABLE nq_shops (id bigserial PRIMARY KEY, name text NOT NULL UNIQUE)",
    "CREATE TABLE nq_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES nq_shops(id), name text NOT NULL)",
    "CREATE TABLE nq_posts (id bigserial PRIMARY KEY, title text NOT NULL)",
    "CREATE TABLE nq_people (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE nq_readers (id bigserial PRIMARY KEY, post_id bigint NOT NULL, person_id bigint NOT NULL)",
    "CREATE TABLE nq_customers (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE nq_orders (id bigserial PRIMARY KEY, billing_id bigint, shipping_id bigint)",
];

/// `shop = Shop.new(name: "North"); shop.items.build(name: "Tea"); shop.items.build(name: "Mug")`,
/// then read `shop.items` before `save`.
async fn guide_targets_page(db: &Db) -> Result<()> {
    let graph = Graph::create(Shop::new().set(Shop::name, "North"))
        .has_many(Shop::items, Item::new().set(Item::name, "Tea"))
        .has_many(Shop::items, Item::new().set(Item::name, "Mug"));
    let names: Vec<_> = graph
        .targets(Shop::items)
        .iter()
        .map(|t| t.get(Item::name))
        .collect();
    assert_eq!(names, [Some("Tea".to_owned()), Some("Mug".to_owned())]);
    assert!(graph
        .targets(Shop::items)
        .iter()
        .all(|t| t.new_record() && !t.marked_for_destruction()));
    let shop = graph.save().on(db).await?;
    assert_eq!(shop.related(Shop::items).count().on(db).await?, 2);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_targets_page(db).await?;

    // A stored item queued for destruction is a target that is not new and is marked.
    let shop = Shop::new().set(Shop::name, "South").create().on(db).await?;
    let mug = Item::new()
        .set(Item::shop_id, shop.id)
        .set(Item::name, "Mug")
        .create()
        .on(db)
        .await?;
    let graph = Graph::of(&shop)
        .has_many(Shop::items, Item::new().set(Item::name, "Cup"))
        .has_many(Shop::items, Destroy(mug));
    let targets = graph.targets(Shop::items);
    assert_eq!(targets.len(), 2);
    assert_eq!(graph.attached(Shop::items), 2);
    assert!(targets[0].new_record());
    assert_eq!(targets[0].get(Item::name), Some("Cup".to_owned()));
    assert!(!targets[0].marked_for_destruction());
    assert!(!targets[1].new_record());
    assert!(targets[1].marked_for_destruction());
    assert_eq!(targets[1].get(Item::name), None);

    // Another relation's targets are not listed, and nothing was written by reading.
    assert!(Graph::of(&shop).targets(Shop::items).is_empty());
    assert_eq!(shop.related(Shop::items).count().on(db).await?, 1);

    // A `belongs_to` parent attached to a new child is a target of the child's graph.
    let child = Graph::create(Item::new().set(Item::name, "Spoon"))
        .belongs_to(Item::shop, Shop::new().set(Shop::name, "East"));
    assert_eq!(child.attached(Item::shop), 1);
    let parents = child.targets(Item::shop);
    assert_eq!(parents.len(), 1);
    assert!(parents[0].new_record());
    assert_eq!(parents[0].get(Shop::name), Some("East".to_owned()));

    // A `through` target is listed under its relation, and its join record under the join name.
    let through = Graph::create(Post::new().set(Post::title, "Hello"))
        .through(Post::people, Person::new().set(Person::name, "Sean"));
    assert_eq!(through.attached(Post::people), 1);
    assert_eq!(through.attached(Post::readers), 1);
    let people = through.targets(Post::people);
    assert_eq!(people.len(), 1);
    assert!(people[0].new_record());
    assert_eq!(people[0].get(Person::name), Some("Sean".to_owned()));
    let joins = through.targets(Post::readers);
    assert_eq!(joins.len(), 1);
    assert!(joins[0].new_record());
    assert_eq!(joins[0].get(Reader::post_id), None);

    // One new parent for two `belongs_to` relations is a target of each.
    let order = Graph::create(Order::new()).belongs_to_both(
        Order::billing,
        Order::shipping,
        Customer::new().set(Customer::name, "Ann"),
    );
    assert_eq!(order.attached(Order::billing), 1);
    assert_eq!(order.attached(Order::shipping), 1);
    assert_eq!(
        order.targets(Order::billing)[0].get(Customer::name),
        Some("Ann".to_owned())
    );
    assert_eq!(
        order.targets(Order::shipping)[0].get(Customer::name),
        Some("Ann".to_owned())
    );

    // `set_ids` lists the keys: stored targets with no values to read.
    let spoon = Item::new()
        .set(Item::shop_id, shop.id)
        .set(Item::name, "Spoon")
        .create()
        .on(db)
        .await?;
    let ids = Graph::of(&shop).set_ids(Shop::items, [spoon.id]);
    assert_eq!(ids.attached(Shop::items), 1);
    let keys = ids.targets(Shop::items);
    assert_eq!(keys.len(), 1);
    assert!(!keys[0].new_record());
    assert!(!keys[0].marked_for_destruction());
    assert_eq!(keys[0].get(Item::name), None);

    // A failed `save_ref` keeps the graph; once the clash is gone, a second one writes it.
    let clash = Shop::new().set(Shop::name, "Dup").create().on(db).await?;
    let retry = Graph::create(Shop::new().set(Shop::name, "Dup"))
        .has_many(Shop::items, Item::new().set(Item::name, "Fork"));
    assert!(retry.save_ref().on(db).await.is_err());
    assert_eq!(retry.targets(Shop::items).len(), 1);
    clash.destroy().on(db).await?;
    let saved = retry.save_ref().on(db).await?;
    assert_eq!(saved.related(Shop::items).count().on(db).await?, 1);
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
        eprintln!("nq_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE nq_orders",
        "DROP TABLE nq_customers",
        "DROP TABLE nq_readers",
        "DROP TABLE nq_people",
        "DROP TABLE nq_posts",
        "DROP TABLE nq_items",
        "DROP TABLE nq_shops",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
