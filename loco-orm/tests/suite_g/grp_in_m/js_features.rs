//! `eager_load_as` (a relation whose target is the owner's own table, read under
//! a typed alias) and joins inside relation scopes. The statements are snapshotted on SQLite and
//! Postgres; behaviour runs on SQLite always and on Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §114 is `guide_js_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "js_nodes")]
#[has_many(children: Node, foreign_key = parent_id)]
#[belongs_to(parent: Node, foreign_key = parent_id)]
pub struct Node {
    pub id: Id<Node>,
    pub parent_id: Option<Id<Node>>,
    pub label: String,
}

loco_orm::alias!(pub ChildNodes = Node as "children_js_nodes");
loco_orm::alias!(pub HotItems = Item as "hot_js_items");

#[model(table_name = "js_kinds")]
pub struct Kind {
    pub id: Id<Kind>,
    pub name: String,
}

#[model(table_name = "js_shops")]
#[has_many(items: Item, foreign_key = shop_id)]
#[has_many(hot_items: Item, foreign_key = shop_id,
    scope = |q| q.left_joins(Item::kind).filter(Kind::name.eq("hot")))]
#[has_many(hot_kinds: Kind, through = hot_items, source = kind)]
#[has_and_belongs_to_many(tagged: Tag, join_table = "js_shops_tags",
    scope = |q| q.left_joins(Tag::kind).filter(Kind::name.eq("hot")))]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model(table_name = "js_items")]
#[belongs_to(shop: Shop)]
#[belongs_to(kind: Kind)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub kind_id: Option<Id<Kind>>,
    pub name: String,
}

#[model(table_name = "js_tags")]
#[belongs_to(kind: Kind)]
pub struct Tag {
    pub id: Id<Tag>,
    pub kind_id: Option<Id<Kind>>,
    pub name: String,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE js_nodes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     parent_id INTEGER REFERENCES js_nodes(id), label TEXT NOT NULL)",
    "CREATE TABLE js_kinds (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE js_shops (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE js_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shop_id INTEGER NOT NULL REFERENCES js_shops(id), \
     kind_id INTEGER REFERENCES js_kinds(id), name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS js_items",
    "DROP TABLE IF EXISTS js_shops",
    "DROP TABLE IF EXISTS js_kinds",
    "DROP TABLE IF EXISTS js_nodes",
    "CREATE TABLE js_nodes (id bigserial PRIMARY KEY, \
     parent_id bigint REFERENCES js_nodes(id), label text NOT NULL)",
    "CREATE TABLE js_kinds (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE js_shops (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE js_items (id bigserial PRIMARY KEY, \
     shop_id bigint NOT NULL REFERENCES js_shops(id), \
     kind_id bigint REFERENCES js_kinds(id), name text NOT NULL)",
];

type Log = Arc<Mutex<Vec<String>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

/// `root` (children `a`, `b`), `leaf` (no children).
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let root = Node::new().set(Node::label, "root").create().on(db).await?;
    Node::new()
        .set(Node::label, "a")
        .set(Node::parent_id, Some(root.id))
        .create()
        .on(db)
        .await?;
    Node::new()
        .set(Node::label, "b")
        .set(Node::parent_id, Some(root.id))
        .create()
        .on(db)
        .await?;
    Node::new().set(Node::label, "leaf").create().on(db).await?;
    let hot = Kind::new().set(Kind::name, "hot").create().on(db).await?;
    let cold = Kind::new().set(Kind::name, "cold").create().on(db).await?;
    let north = Shop::new().set(Shop::name, "North").create().on(db).await?;
    let south = Shop::new().set(Shop::name, "South").create().on(db).await?;
    Shop::new().set(Shop::name, "Empty").create().on(db).await?;
    for (shop, kind, name) in [
        (north.id, Some(hot.id), "Tea"),
        (north.id, Some(cold.id), "Coffee"),
        (north.id, None, "Mug"),
        (south.id, Some(hot.id), "Cup"),
    ] {
        Item::new()
            .set(Item::shop_id, shop)
            .set(Item::kind_id, kind)
            .set(Item::name, name)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// `Node.eager_load(:children)` reads the table twice: the second read is `children_js_nodes`.
async fn guide_js_page(db: &Db, log: &Log) -> Result<()> {
    take(log);
    let nodes = Node::query()
        .eager_load_as::<ChildNodes, _, _>(Node::children)
        .filter(Node::parent_id.is_null())
        .order(Node::id)
        .all()
        .on(db)
        .await?;
    let labels: Vec<_> = nodes.iter().map(|n| n.label.as_str()).collect();
    assert_eq!(labels, ["root", "leaf"]);
    let counts: Vec<_> = nodes.iter().map(|n| n.children().len()).collect();
    assert_eq!(counts, [2, 0]);
    assert_eq!(take(log).len(), 1);

    // A condition on the joined rows names the alias.
    let with_a = Node::query()
        .eager_load_as::<ChildNodes, _, _>(Node::children)
        .filter(ChildNodes::col(Node::label).eq("a"))
        .all()
        .on(db)
        .await?;
    assert_eq!(with_a.len(), 1);
    assert_eq!(with_a[0].label, "root");
    let kids: Vec<_> = with_a[0]
        .children()
        .iter()
        .map(|n| n.label.as_str())
        .collect();
    assert_eq!(kids, ["a"]);
    assert_eq!(take(log).len(), 1);

    // A relation scope that joins (`-> { left_joins(:kind).where(kinds: { name: "hot" }) }`) is
    // read by `includes`, `eager_load`, `joins` and `exists` as it is by `related`.
    let preloaded = Shop::query()
        .includes(Shop::hot_items)
        .order(Shop::id)
        .all()
        .on(db)
        .await?;
    let hot: Vec<Vec<&str>> = preloaded
        .iter()
        .map(|s| s.hot_items().iter().map(|i| i.name.as_str()).collect())
        .collect();
    assert_eq!(hot, [vec!["Tea"], vec!["Cup"], vec![]]);
    assert_eq!(take(log).len(), 2);

    let eager = Shop::query()
        .eager_load(Shop::hot_items)
        .order(Shop::id)
        .all()
        .on(db)
        .await?;
    // Rails writes the scope's condition on `kinds` into the `ON` of the scope's join, so over a
    // `LEFT JOIN` it narrows the kind that is read, not the items: every item of North stays.
    let all: Vec<Vec<&str>> = eager
        .iter()
        .map(|s| {
            let mut names: Vec<&str> = s.hot_items().iter().map(|i| i.name.as_str()).collect();
            names.sort_unstable();
            names
        })
        .collect();
    assert_eq!(all, [vec!["Coffee", "Mug", "Tea"], vec!["Cup"], vec![]]);
    assert_eq!(take(log).len(), 1);

    let joined = Shop::query()
        .joins(Shop::hot_items)
        .order(Shop::id)
        .all()
        .on(db)
        .await?;
    // As Rails: the condition narrows the joined `kinds`, not the items, so North repeats per item.
    let names: Vec<_> = joined.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["North", "North", "North", "South"]);

    let with_hot = Shop::query()
        .filter(Shop::hot_items.exists())
        .distinct()
        .order(Shop::id)
        .all()
        .on(db)
        .await?;
    let names: Vec<_> = with_hot.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["North", "South"]);
    take(log);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    let log = record(db);
    guide_js_page(db, &log).await?;
    Ok(())
}

async fn snapshots(db: &Db, log: &Log, expected: &[&str]) -> Result<()> {
    take(log);
    Node::query()
        .eager_load_as::<ChildNodes, _, _>(Node::children)
        .filter(ChildNodes::col(Node::label).eq("a"))
        .all()
        .on(db)
        .await?;
    let sent = take(log);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0], expected[0], "{}", sent[0]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await?;
    let log = record(&db);
    snapshots(
        &db,
        &log,
        &[
            r#"SELECT "js_nodes"."id" AS "t0_r0", "js_nodes"."parent_id" AS "t0_r1", "js_nodes"."label" AS "t0_r2", "children_js_nodes"."id" AS "t1_r0", "children_js_nodes"."parent_id" AS "t1_r1", "children_js_nodes"."label" AS "t1_r2" FROM "js_nodes" LEFT OUTER JOIN "js_nodes" AS "children_js_nodes" ON "children_js_nodes"."parent_id" = "js_nodes"."id" WHERE "children_js_nodes"."label" = ?"#,
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("js_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    let log = record(&db);
    snapshots(
        &db,
        &log,
        &[
            r#"SELECT "js_nodes"."id" AS "t0_r0", "js_nodes"."parent_id" AS "t0_r1", "js_nodes"."label" AS "t0_r2", "children_js_nodes"."id" AS "t1_r0", "children_js_nodes"."parent_id" AS "t1_r1", "children_js_nodes"."label" AS "t1_r2" FROM "js_nodes" LEFT OUTER JOIN "js_nodes" AS "children_js_nodes" ON "children_js_nodes"."parent_id" = "js_nodes"."id" WHERE "children_js_nodes"."label" = $1"#,
        ],
    )
    .await?;
    raw::execute("DROP TABLE js_nodes").run().on(&db).await?;
    Ok(())
}

#[test]
fn scope_join_sql() {
    let expected = [
        (
            Dialect::Sqlite,
            r#"SELECT "js_shops"."id" AS "t0_r0", "js_shops"."name" AS "t0_r1", "js_items"."id" AS "t1_r0", "js_items"."shop_id" AS "t1_r1", "js_items"."kind_id" AS "t1_r2", "js_items"."name" AS "t1_r3" FROM "js_shops" LEFT OUTER JOIN "js_items" ON "js_items"."shop_id" = "js_shops"."id" LEFT OUTER JOIN "js_kinds" ON "js_kinds"."id" = "js_items"."kind_id" AND "js_kinds"."name" = ?"#,
            r#"SELECT "js_shops"."id" FROM "js_shops" INNER JOIN "js_items" ON "js_items"."shop_id" = "js_shops"."id" LEFT OUTER JOIN "js_kinds" ON "js_kinds"."id" = "js_items"."kind_id" AND "js_kinds"."name" = ?"#,
            r#"SELECT "js_shops"."id" FROM "js_shops" INNER JOIN "js_items" ON "js_items"."shop_id" = "js_shops"."id" LEFT OUTER JOIN "js_kinds" ON "js_kinds"."id" = "js_items"."kind_id" AND "js_kinds"."name" = ? WHERE "js_items"."shop_id" IS NOT NULL"#,
        ),
        (
            Dialect::Postgres,
            r#"SELECT "js_shops"."id" AS "t0_r0", "js_shops"."name" AS "t0_r1", "js_items"."id" AS "t1_r0", "js_items"."shop_id" AS "t1_r1", "js_items"."kind_id" AS "t1_r2", "js_items"."name" AS "t1_r3" FROM "js_shops" LEFT OUTER JOIN "js_items" ON "js_items"."shop_id" = "js_shops"."id" LEFT OUTER JOIN "js_kinds" ON "js_kinds"."id" = "js_items"."kind_id" AND "js_kinds"."name" = $1"#,
            r#"SELECT "js_shops"."id" FROM "js_shops" INNER JOIN "js_items" ON "js_items"."shop_id" = "js_shops"."id" LEFT OUTER JOIN "js_kinds" ON "js_kinds"."id" = "js_items"."kind_id" AND "js_kinds"."name" = $1"#,
            r#"SELECT "js_shops"."id" FROM "js_shops" INNER JOIN "js_items" ON "js_items"."shop_id" = "js_shops"."id" LEFT OUTER JOIN "js_kinds" ON "js_kinds"."id" = "js_items"."kind_id" AND "js_kinds"."name" = $1 WHERE "js_items"."shop_id" IS NOT NULL"#,
        ),
    ];
    for (d, eager, join, exists) in expected {
        assert_eq!(
            Shop::query().eager_load(Shop::hot_items).to_sql(d).unwrap(),
            eager
        );
        assert_eq!(
            Shop::query()
                .joins(Shop::hot_items)
                .select(Shop::id)
                .to_sql(d)
                .unwrap(),
            join
        );
        assert_eq!(
            Shop::query()
                .filter(Shop::hot_items.exists())
                .select(Shop::id)
                .to_sql(d)
                .unwrap(),
            exists
        );
    }
}

/// An aliased join along a relation whose scope joins (`join_alias`, `left_join_alias`,
/// `eager_load_as`) keeps the scope's join: the join of `js_kinds` follows the aliased link, and
/// the scope's condition on it stays in that join's `ON`.
#[test]
fn scope_joins_follow_an_aliased_link() {
    let tail = r#" LEFT OUTER JOIN "js_kinds" ON "js_kinds"."id" = "hot_js_items"."kind_id" AND "js_kinds"."name" = "#;
    for (d, bind) in [(Dialect::Sqlite, "?"), (Dialect::Postgres, "$1")] {
        let link = r#""js_items" AS "hot_js_items" ON "hot_js_items"."shop_id" = "js_shops"."id""#;
        assert_eq!(
            Shop::query()
                .join_alias::<HotItems, _, _>(Shop::hot_items)
                .select(Shop::id)
                .to_sql(d)
                .unwrap(),
            format!(r#"SELECT "js_shops"."id" FROM "js_shops" INNER JOIN {link}{tail}{bind}"#),
        );
        assert_eq!(
            Shop::query()
                .left_join_alias::<HotItems, _, _>(Shop::hot_items)
                .select(Shop::id)
                .to_sql(d)
                .unwrap(),
            format!(r#"SELECT "js_shops"."id" FROM "js_shops" LEFT OUTER JOIN {link}{tail}{bind}"#),
        );
        assert_eq!(
            Shop::query()
                .eager_load_as::<HotItems, _, _>(Shop::hot_items)
                .to_sql(d)
                .unwrap(),
            format!(
                r#"SELECT "js_shops"."id" AS "t0_r0", "js_shops"."name" AS "t0_r1", "hot_js_items"."id" AS "t1_r0", "hot_js_items"."shop_id" AS "t1_r1", "hot_js_items"."kind_id" AS "t1_r2", "hot_js_items"."name" AS "t1_r3" FROM "js_shops" LEFT OUTER JOIN {link}{tail}{bind}"#
            ),
        );
    }
}

/// A writer along a relation whose scope joins refuses and names the write, not `related`:
/// `dependent` (`delete_all` and `nullify`), a through writer and a habtm writer.
#[tokio::test]
async fn a_write_along_a_scope_join_keeps_the_join_or_is_refused() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    for statement in [
        "CREATE TABLE js_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         kind_id INTEGER REFERENCES js_kinds(id), name TEXT NOT NULL)",
        "CREATE TABLE js_shops_tags (shop_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    let shop = Shop::query()
        .order(Shop::id)
        .first()
        .on(&db)
        .await?
        .unwrap();
    let kind = Kind::query()
        .order(Kind::id)
        .first()
        .on(&db)
        .await?
        .unwrap();
    let tag = Tag::new().set(Tag::name, "t").create().on(&db).await?;
    let refused = |what: &str, got: Result<()>| {
        assert!(
            matches!(&got, Err(Error::Unsupported { feature, .. }) if *feature == loco_orm::load::WRITE_SCOPE_JOINS),
            "{what}: {got:?}"
        );
    };
    // A `has_many` keeps the join: its hot item goes, and no other (`shop_id` is NOT NULL, so a
    // `nullify` that reached one would fail).
    delete_dependents(Shop::hot_items, Dependent::DeleteAll, &shop, &db).await?;
    delete_dependents(Shop::hot_items, Dependent::Nullify, &shop, &db).await?;
    let mut left = Item::query().pluck(Item::name).on(&db).await?;
    left.sort();
    assert_eq!(left, ["Coffee", "Cup", "Mug"]);
    refused(
        "through writer",
        shop.assoc(Shop::hot_kinds)
            .delete(&kind)
            .on(&db)
            .await
            .map(|_| ()),
    );
    refused(
        "habtm writer",
        shop.assoc(Shop::tagged).push(&tag).on(&db).await,
    );
    Ok(())
}

async fn delete_dependents<R: loco_orm::load::Relation>(
    _relation: R,
    how: Dependent,
    owner: &R::Source,
    db: &Db,
) -> Result<()>
where
    R::Target: loco_orm::Keyed,
{
    loco_orm::write::run_dependent::<R, _>(how, owner, db).await
}
