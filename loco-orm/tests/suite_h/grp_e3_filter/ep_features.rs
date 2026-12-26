//! Eager loading and preload statement shape: a preload of a relation whose scope
//! reads the owner (`scope_with = |q, owner| ..`, Rails `->(author) { .. }`) sends one
//! statement per owner; `eager_load` of it is a `Configuration` error (Rails `ArgumentError`).
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set. Guide §136 is `guide_owner_scope_preload`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ep_shops")]
#[has_many(items: Item, foreign_key = shop_id)]
#[has_many(north_items: Item, foreign_key = shop_id, scope = |q| q.filter(Item::name.like("North%")))]
#[has_many(tags: Tag, through = items, source = tags)]
#[has_many(north_tags: Tag, through = north_items, source = tags)]
#[has_many(own_items: Item, foreign_key = shop_id,
    scope_with = |q, shop| q.filter(Item::name.like(format!("{}%", shop.name))))]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
    /// A `json` column: not comparable, so a `DISTINCT` over whole rows fails on PostgreSQL.
    pub meta: Json<Meta>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Meta {
    pub note: String,
}

#[model(table_name = "ep_items")]
#[belongs_to(shop: Shop)]
#[belongs_to(home: Shop, foreign_key = home_id,
    scope_with = |q, item| q.filter(Shop::name.like(format!("{}%", item.name.split(' ').next().unwrap_or_default()))))]
#[has_many(tags: Tag, foreign_key = item_id)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub home_id: Option<Id<Shop>>,
    pub name: String,
}

#[model(table_name = "ep_tags")]
#[belongs_to(item: Item)]
pub struct Tag {
    pub id: Id<Tag>,
    pub item_id: Id<Item>,
    pub label: String,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE ep_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, item_id INTEGER NOT NULL, label TEXT NOT NULL)",
    "CREATE TABLE ep_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, meta TEXT NOT NULL)",
    "CREATE TABLE ep_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES ep_shops(id), home_id INTEGER, name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS ep_tags",
    "CREATE TABLE ep_tags (id bigserial PRIMARY KEY, item_id bigint NOT NULL, label text NOT NULL)",
    "DROP TABLE IF EXISTS ep_items",
    "DROP TABLE IF EXISTS ep_shops",
    "CREATE TABLE ep_shops (id bigserial PRIMARY KEY, name text NOT NULL, meta json NOT NULL)",
    "CREATE TABLE ep_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES ep_shops(id), home_id bigint, name text NOT NULL)",
];

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let north = Shop::new()
        .set(Shop::name, "North")
        .set(Shop::meta, Json(Meta { note: "n".into() }))
        .create()
        .on(db)
        .await?;
    let south = Shop::new()
        .set(Shop::name, "South")
        .set(Shop::meta, Json(Meta { note: "s".into() }))
        .create()
        .on(db)
        .await?;
    for (shop, name) in [
        (north.id, "North Tea"),
        (north.id, "Coffee"),
        (south.id, "South Mug"),
        (south.id, "North Mug"),
    ] {
        // Two items share the home `South`: their owner scopes tell them apart.
        let home = name.ends_with("Mug").then_some(south.id);
        let item = Item::new()
            .set(Item::shop_id, shop)
            .set(Item::home_id, home)
            .set(Item::name, name)
            .create()
            .on(db)
            .await?;
        Tag::new()
            .set(Tag::item_id, item.id)
            .set(Tag::label, format!("tag of {name}"))
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// Rails `Author.preload(:posts_with_signature)`: each owner's rows, read with that owner.
async fn guide_owner_scope_preload(db: &Db) -> Result<()> {
    let shops = Shop::query()
        .includes(Shop::own_items)
        .order(Shop::id)
        .all()
        .on(db)
        .await?;
    let names: Vec<Vec<&str>> = shops
        .iter()
        .map(|s| s.own_items().iter().map(|i| i.name.as_str()).collect())
        .collect();
    assert_eq!(names, [vec!["North Tea"], vec!["South Mug"]]);
    // `eager_load` joins every owner at once, so a scope that reads one owner is refused.
    let refused = Shop::query().eager_load(Shop::own_items).all().on(db).await;
    let message = refused.unwrap_err().to_string();
    assert!(
        message.contains("association scope 'own_items' is instance dependent"),
        "{message}"
    );
    Ok(())
}

/// One member of a collection that is not loaded is read through the owner's scope too.
async fn members_of_an_owner_scope(db: &Db) -> Result<()> {
    let shops = Shop::query().order(Shop::id).all().on(db).await?;
    let mut items = shops[1].assoc(Shop::own_items).collection();
    let name = |entry: Option<loco_orm::write::Entry<Item>>| match entry {
        Some(loco_orm::write::Entry::Stored(item)) => item.name,
        _ => String::new(),
    };
    assert_eq!(name(items.nth(0).on(db).await?), "South Mug");
    assert_eq!(name(items.last_entry().on(db).await?), "South Mug");
    assert_eq!(items.take(5).on(db).await?.len(), 1);
    assert!(!items.loaded());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    guide_owner_scope_preload(&db).await?;
    members_of_an_owner_scope(&db).await?;
    statement_count(&db).await?;
    limited_order(&db).await?;
    hop_by_hop(&db).await?;
    hop_sql(&db).await?;
    belongs_to_owner_scope(&db).await?;
    nested_eager_load(&db).await?;
    nested_alias_eager_load(&db).await?;
    nested_eager_refusals(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ep_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_owner_scope_preload(&db).await?;
    members_of_an_owner_scope(&db).await?;
    statement_count(&db).await?;
    limited_order(&db).await?;
    hop_by_hop(&db).await?;
    hop_sql(&db).await?;
    belongs_to_owner_scope(&db).await?;
    nested_eager_load(&db).await?;
    nested_alias_eager_load(&db).await?;
    nested_eager_refusals(&db).await?;
    for statement in [
        "DROP TABLE ep_tags",
        "DROP TABLE ep_items",
        "DROP TABLE ep_shops",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}

/// A `belongs_to` whose scope reads the owner keeps each owner's row apart, though two owners
/// share the key (Rails `Preloader::Branch` reads one scope per record).
async fn belongs_to_owner_scope(db: &Db) -> Result<()> {
    let items = Item::query()
        .includes(Item::home)
        .order(Item::id)
        .all()
        .on(db)
        .await?;
    let homes: Vec<(&str, Option<&str>)> = items
        .iter()
        .map(|i| (i.name.as_str(), i.home().map(|s| s.name.as_str())))
        .collect();
    assert_eq!(
        homes,
        [
            ("North Tea", None),
            ("Coffee", None),
            ("South Mug", Some("South")),
            ("North Mug", None),
        ]
    );
    Ok(())
}

/// A nested `eager_load` joins every level into one statement (Rails `JoinDependency`): a
/// condition on the second level's table is expressible, and the graph is deduplicated per level.
async fn nested_eager_load(db: &Db) -> Result<()> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    std::mem::take(&mut *log.lock().unwrap());
    let shops = Shop::query()
        .eager_load(Shop::items.eager_load(Item::tags))
        .order(Shop::id.asc())
        .all()
        .on(db)
        .await?;
    let sent = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sent.len(), 1, "{sent:?}");
    let mut labels: Vec<Vec<&str>> = shops
        .iter()
        .map(|s| {
            let mut tags: Vec<&str> = s
                .items()
                .iter()
                .flat_map(|i| i.tags().iter().map(|t| t.label.as_str()))
                .collect();
            tags.sort_unstable();
            tags
        })
        .collect();
    assert_eq!(labels.remove(0), ["tag of Coffee", "tag of North Tea"]);
    assert_eq!(labels.remove(0), ["tag of North Mug", "tag of South Mug"]);
    // A condition on the second level keeps the shops that have such a tag, with all their items.
    let filtered = Shop::query()
        .eager_load(Shop::items.eager_load(Item::tags))
        .filter(Tag::label.eq("tag of Coffee"))
        .all()
        .on(db)
        .await?;
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].name, "North");
    Ok(())
}

/// A tree that reaches one table by two paths reads the second visit under Rails' alias
/// (`alias_tracker`: `<association>_<parent table>`), and what hangs off it follows the alias:
/// `items` and the scoped `north_items` both join `ep_items`, each with its own `tags`.
async fn nested_alias_eager_load(db: &Db) -> Result<()> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    std::mem::take(&mut *log.lock().unwrap());
    let shops = Shop::query()
        .eager_load(Shop::items.eager_load(Item::tags))
        .eager_load(Shop::north_items.eager_load(Item::tags))
        .order(Shop::id.asc())
        .all()
        .on(db)
        .await?;
    let sent = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("north_items_ep_shops"), "{}", sent[0]);
    // Rails names the nested link `<plural>_<parent table>`: the parent's table, not its alias.
    assert!(
        sent[0].contains("\"ep_tags\" AS \"tags_ep_items\""),
        "{}",
        sent[0]
    );
    let read: Vec<(&str, Vec<&str>, Vec<&str>)> = shops
        .iter()
        .map(|s| {
            let mut items: Vec<&str> = s.items().iter().map(|i| i.name.as_str()).collect();
            items.sort_unstable();
            let mut north_tags: Vec<&str> = s
                .north_items()
                .iter()
                .flat_map(|i| i.tags().iter().map(|t| t.label.as_str()))
                .collect();
            north_tags.sort_unstable();
            (s.name.as_str(), items, north_tags)
        })
        .collect();
    assert_eq!(
        read,
        [
            (
                "North",
                vec!["Coffee", "North Tea"],
                vec!["tag of North Tea"]
            ),
            (
                "South",
                vec!["North Mug", "South Mug"],
                vec!["tag of North Mug"]
            ),
        ]
    );
    // The first visit keeps its table's name: its tags are the whole tree's, not the second's.
    let first: Vec<Vec<&str>> = shops
        .iter()
        .map(|s| {
            let mut tags: Vec<&str> = s
                .items()
                .iter()
                .flat_map(|i| i.tags().iter().map(|t| t.label.as_str()))
                .collect();
            tags.sort_unstable();
            tags
        })
        .collect();
    assert_eq!(
        first,
        [
            vec!["tag of Coffee", "tag of North Tea"],
            vec!["tag of North Mug", "tag of South Mug"],
        ]
    );
    Ok(())
}

/// A nested `eager_load` level is a join: a `filter` on it is refused, not dropped, and so is a
/// scope that reads the owner (Rails raises for an instance-dependent scope at any level).
async fn nested_eager_refusals(db: &Db) -> Result<()> {
    let filtered = Shop::query()
        .eager_load(Shop::items.eager_load(Item::tags.filter(Tag::label.eq("tag of Coffee"))))
        .all()
        .on(db)
        .await;
    assert!(filtered
        .unwrap_err()
        .to_string()
        .contains("needs `includes`"));
    let owner_scoped = Shop::query()
        .eager_load(Shop::items.eager_load(Item::home))
        .all()
        .on(db)
        .await;
    assert!(owner_scoped
        .unwrap_err()
        .to_string()
        .contains("instance dependent"));
    Ok(())
}

/// A limit over `eager_load` of a collection windows the parents under the order's joined column
/// (Rails `limited_ids_for`: `DISTINCT` key and order columns), then reads the parents' rows.
async fn limited_order(db: &Db) -> Result<()> {
    let shops = Shop::query()
        .eager_load(Shop::items)
        .order(Item::name.asc())
        .limit(1)
        .all()
        .on(db)
        .await?;
    assert_eq!(shops.len(), 1);
    assert_eq!(shops[0].name, "North");
    assert_eq!(shops[0].items().len(), 2);
    Ok(())
}

/// A `Preloader` reads a `through` hop by hop (Rails `Preloader::ThroughAssociation`): the two
/// relations below read `items` with different scopes, and their `tags` in one statement.
async fn hop_by_hop(db: &Db) -> Result<()> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    let north = Shop::query().order(Shop::id).first().on(db).await?.unwrap();
    std::mem::take(&mut *log.lock().unwrap());
    let loaded = Preloader::on(vec![north])
        .includes(Shop::north_tags)
        .includes(Shop::tags)
        .run()
        .on(db)
        .await?;
    let sent = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sent.len(), 3, "{sent:?}");
    let mut north_tags: Vec<&str> = loaded[0]
        .north_tags()
        .iter()
        .map(|t| t.label.as_str())
        .collect();
    north_tags.sort_unstable();
    assert_eq!(north_tags, ["tag of North Tea"]);
    let mut all_tags: Vec<&str> = loaded[0].tags().iter().map(|t| t.label.as_str()).collect();
    all_tags.sort_unstable();
    assert_eq!(all_tags, ["tag of Coffee", "tag of North Tea"]);
    Ok(())
}

/// The statements of one owner's `through` preload: the middle table is read as
/// `ep_items.*` for `= <key>`, the target for the keys that table holds; SQL snapshot.
async fn hop_sql(db: &Db) -> Result<()> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    let shop = Shop::query().order(Shop::id).first().on(db).await?.unwrap();
    std::mem::take(&mut *log.lock().unwrap());
    Preloader::on(vec![shop])
        .includes(Shop::tags)
        .run()
        .on(db)
        .await?;
    let sent = std::mem::take(&mut *log.lock().unwrap());
    let sent: Vec<String> = sent
        .iter()
        .map(|s| s.replace("$1", "?").replace("$2", "?"))
        .collect();
    assert_eq!(
        sent,
        [
            r#"SELECT "ep_items".* FROM "ep_items" WHERE "ep_items"."shop_id" = ?"#,
            r#"SELECT "ep_tags"."id", "ep_tags"."item_id", "ep_tags"."label" FROM "ep_tags" WHERE "ep_tags"."item_id" IN (?, ?)"#,
        ]
    );
    Ok(())
}

/// One statement for the owners and one per owner: three for two shops, on both dialects.
async fn statement_count(db: &Db) -> Result<()> {
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    Shop::query().includes(Shop::own_items).all().on(db).await?;
    let sent = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sent.len(), 3, "{sent:?}");
    Ok(())
}
