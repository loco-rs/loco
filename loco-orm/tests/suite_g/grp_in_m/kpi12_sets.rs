//! KPI 12 (D1700): CTEs, set operations, windows, bulk writes, expression selects and orders,
//! `none`, `in_order_of` and keyset paging executed under the contexts of the maturity space on
//! SQLite and PostgreSQL (when `ORM_PG_URL` is set). `DISTINCT ON` (`page.distinct_on`) has no
//! typed API in loco-orm, so it is not covered here.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;
use super::scratch;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{excluded, raw, ConnectOptions, Transact};

#[model(table_name = "ks_items")]
pub struct Item {
    pub id: Id<Item>,
    pub grp: i64,
    pub name: String,
    pub score: i32,
}

#[model(table_name = "ks_nodes")]
pub struct Node {
    pub id: Id<Node>,
    pub parent_id: Option<Id<Node>>,
    pub name: String,
}

#[model(table_name = "ks_parts")]
pub struct Part {
    pub id: Id<Part>,
    pub code: String,
    pub hits: i32,
}

/// A CTE shape: per group, how many items.
#[model(table_name = "ks_counts", primary_key = none)]
pub struct Counts {
    pub grp: i64,
    pub n: i64,
}

/// A recursive CTE shape: a node and its parent.
#[model(table_name = "ks_tree")]
pub struct Tree {
    #[primary_key]
    pub id: Id<Node>,
    pub parent_id: Option<Id<Node>>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE ks_items (id INTEGER PRIMARY KEY AUTOINCREMENT, grp INTEGER NOT NULL, \
     name TEXT NOT NULL, score INTEGER NOT NULL)",
    "CREATE TABLE ks_nodes (id INTEGER PRIMARY KEY AUTOINCREMENT, parent_id INTEGER, \
     name TEXT NOT NULL)",
    "CREATE TABLE ks_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL UNIQUE, \
     hits INTEGER NOT NULL)",
];
const PG_DDL: [&str; 3] = [
    "CREATE TABLE ks_items (id bigserial PRIMARY KEY, grp bigint NOT NULL, name text NOT NULL, \
     score integer NOT NULL)",
    "CREATE TABLE ks_nodes (id bigserial PRIMARY KEY, parent_id bigint, name text NOT NULL)",
    "CREATE TABLE ks_parts (id bigserial PRIMARY KEY, code text NOT NULL UNIQUE, \
     hits integer NOT NULL)",
];

async fn setup(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    for (grp, name, score) in [
        (1, "a", 10),
        (1, "b", 20),
        (2, "c", 30),
        (2, "d", 30),
        (3, "e", 5),
    ] {
        Item::new()
            .set(Item::grp, grp)
            .set(Item::name, name)
            .set(Item::score, score)
            .create()
            .on(db)
            .await
            .unwrap();
    }
    let root = Node::new()
        .set(Node::name, "root")
        .create()
        .on(db)
        .await
        .unwrap();
    let kid = Node::new()
        .set(Node::parent_id, root.id)
        .set(Node::name, "kid")
        .create()
        .on(db)
        .await
        .unwrap();
    Node::new()
        .set(Node::parent_id, kid.id)
        .set(Node::name, "grandkid")
        .create()
        .on(db)
        .await
        .unwrap();
    Node::new()
        .set(Node::name, "other")
        .create()
        .on(db)
        .await
        .unwrap();
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(ToString::to_string).collect()
}

/// Bulk writes send several statements, so they run in a transaction of their own (a
/// savepoint when `ex` is already one).
async fn bulk(ex: &impl Transact) -> Result<()> {
    ex.transaction(async |tx| -> Result<()> {
        // bulk.insert_all / bulk.upsert / bulk.upsert_all.
        Part::filter(Part::code.like("p%"))
            .delete_all()
            .on(tx)
            .await?;
        let n = Part::insert_all([
            Part::new().set(Part::code, "p1").set(Part::hits, 1),
            Part::new().set(Part::code, "p2").set(Part::hits, 2),
        ])
        .run()
        .on(tx)
        .await?;
        assert_eq!(n, 2);
        Part::upsert(Part::new().set(Part::code, "p1").set(Part::hits, 5))
            .on_conflict(Part::code)
            .set(Part::hits, Part::hits + excluded(Part::hits))
            .run()
            .on(tx)
            .await?;
        assert_eq!(
            Part::filter(Part::code.eq("p1")).sole().on(tx).await?.hits,
            6
        );
        Part::upsert_all([
            Part::new().set(Part::code, "p2").set(Part::hits, 20),
            Part::new().set(Part::code, "p3").set(Part::hits, 30),
        ])
        .on_conflict(Part::code)
        .update_all_columns()
        .run()
        .on(tx)
        .await?;
        let parts: Vec<(String, i32)> = Part::query()
            .order(Part::code)
            .select((Part::code, Part::hits))
            .all()
            .on(tx)
            .await?;
        assert_eq!(
            parts,
            [("p1", 6), ("p2", 20), ("p3", 30)].map(|(c, h)| (c.to_string(), h))
        );
        Ok(())
    })
    .await
}

/// Every feature of the file once, on one executor over the seeded rows.
async fn battery(ex: &impl Transact) -> Result<()> {
    // cte.with: a CTE of per-group counts attached to a query and joined.
    let counts = Query::<Counts>::cte(Item::query().group(Item::grp).select((Item::grp, count())));
    let busy: Vec<i64> = counts
        .clone()
        .filter(Counts::n.ge(2))
        .order(Counts::grp)
        .select(Counts::grp)
        .all()
        .on(ex)
        .await?;
    assert_eq!(busy, [1, 2]);
    let in_busy: Vec<String> = Item::query()
        .with_cte(&counts)
        .join_on::<Counts, _, _>(Counts::grp.eq(Item::grp))
        .filter(Counts::n.ge(2))
        .order(Item::id)
        .select(Item::name)
        .all()
        .on(ex)
        .await?;
    assert_eq!(in_busy, strs(&["a", "b", "c", "d"]));

    // cte.with_recursive: everything below the root.
    let below = Query::<Tree>::recursive_cte(
        Node::filter(Node::name.eq("root")).select((Node::id, Node::parent_id)),
        |tree| {
            tree.join_on::<Node, _, _>(Node::parent_id.eq(Tree::id))
                .select((Node::id, Node::parent_id))
        },
    );
    let names: Vec<String> = Node::query()
        .with_cte(&below)
        .filter(Node::id.in_query(Tree::query().select(Tree::id)))
        .order(Node::id)
        .select(Node::name)
        .all()
        .on(ex)
        .await?;
    assert_eq!(names, strs(&["root", "kid", "grandkid"]));

    // set.union / set.union_all.
    let low = || Item::filter(Item::score.le(10));
    let grp1 = || Item::filter(Item::grp.eq(1));
    let either: Vec<String> = low()
        .union(grp1())
        .order(Item::name)
        .select(Item::name)
        .all()
        .on(ex)
        .await?;
    assert_eq!(either, strs(&["a", "b", "e"]));
    assert_eq!(low().union(grp1()).count().on(ex).await?, 3);
    let all: Vec<i64> = Item::query()
        .filter(Item::grp.eq(1))
        .select(Item::grp)
        .union_all(Item::query().filter(Item::grp.le(2)).select(Item::grp))
        .all()
        .on(ex)
        .await?;
    assert_eq!(all.len(), 6);
    let deduped: Vec<i64> = Item::query()
        .filter(Item::grp.eq(1))
        .select(Item::grp)
        .union(Item::query().filter(Item::grp.le(2)).select(Item::grp))
        .all()
        .on(ex)
        .await?;
    assert_eq!(deduped.len(), 2);

    // window.over: running sum and a rank per group.
    let win: Vec<(String, Option<i64>, i64)> = Item::query()
        .order(Item::id)
        .select((
            Item::name,
            sum(Item::score).over(Window::new().order(Item::id)),
            rank().over(
                Window::new()
                    .partition_by(Item::grp)
                    .order(Item::score.desc()),
            ),
        ))
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        win,
        [
            ("a", Some(10), 2),
            ("b", Some(30), 1),
            ("c", Some(60), 1),
            ("d", Some(90), 1),
            ("e", Some(95), 1)
        ]
        .map(|(n, s, r)| (n.to_string(), s, r))
    );

    bulk(ex).await?;

    // select.expr / order.by_expr: computed columns and an ordering by an expression.
    let exprs: Vec<(String, i32, String)> = Item::query()
        .order((Item::score + 1).desc())
        .order(Item::id)
        .select((Item::name, Item::score + 1, upper(Item::name)))
        .all()
        .on(ex)
        .await?;
    assert_eq!(
        exprs,
        [
            ("c", 31, "C"),
            ("d", 31, "D"),
            ("b", 21, "B"),
            ("a", 11, "A"),
            ("e", 6, "E")
        ]
        .map(|(n, s, u)| (n.to_string(), s, u.to_string()))
    );
    let by_len: Vec<String> = Item::query()
        .order((case().when(Item::grp.eq(3), 0).otherwise(1), Item::id))
        .select(Item::name)
        .all()
        .on(ex)
        .await?;
    assert_eq!(by_len, strs(&["e", "a", "b", "c", "d"]));

    // select.none: matches nothing, sends no rows.
    assert!(Item::query().none().all().on(ex).await?.is_empty());
    assert_eq!(Item::query().none().count().on(ex).await?, 0);
    assert!(Item::filter(Item::grp.eq(1))
        .none()
        .select(Item::name)
        .all()
        .on(ex)
        .await?
        .is_empty());

    // order.in_order_of: only the listed values, in the listed order.
    let listed: Vec<String> = Item::query()
        .in_order_of(Item::name, ["d", "a", "c"])
        .select(Item::name)
        .all()
        .on(ex)
        .await?;
    assert_eq!(listed, strs(&["d", "a", "c"]));
    let unfiltered: Vec<String> = Item::query()
        .in_order_of_unfiltered(Item::name, ["e", "a"])
        .order(Item::id)
        .select(Item::name)
        .all()
        .on(ex)
        .await?;
    assert_eq!(unfiltered, strs(&["e", "a", "b", "c", "d"]));

    // page.keyset: a walk in pages of two equals the whole ordered list.
    let by_score = Keyset::by((Item::score.desc(), Item::id.desc()));
    let mut walked = Vec::new();
    let mut cursor = None;
    let mut pages = 0;
    loop {
        let page = Item::query()
            .keyset(&by_score)
            .after(cursor)
            .limit(2)
            .page(|i| (i.score, i.id))
            .on(ex)
            .await?;
        pages += 1;
        walked.extend(page.items.into_iter().map(|i| i.name));
        cursor = page.next;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(pages, 3);
    assert_eq!(walked, strs(&["d", "c", "b", "a", "e"]));
    Ok(())
}

/// `page.distinct_on` is PostgreSQL only and has no typed API in loco-orm: nothing to run.
async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12s_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(opts(ConnectOptions::new(&url)))
        .await
        .unwrap();
    setup(&db, &SQLITE_DDL).await;
    out.push(("sqlite", db));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kst_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        setup(&db, &PG_DDL).await;
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr;) => { battery($ex).await };
    ($ex:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x; $($rest)*) }).await
    };
}

#[tokio::test]
async fn c_pool() {
    for (_, db) in each_db("pool", |o| o).await {
        battery(&db).await.unwrap();
    }
}
#[tokio::test]
async fn c_tx() {
    for (_, db) in each_db("tx", |o| o).await {
        nest!(&db; t).unwrap();
    }
}
#[tokio::test]
async fn c_savepoint_d1() {
    for (_, db) in each_db("sp1", |o| o).await {
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn c_pool_size_1() {
    for (_, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db).await.unwrap();
        nest!(&db; t s1).unwrap();
    }
}
#[tokio::test]
async fn c_pg_schema() {
    let Some(db) = common::pg("kst_schema").await else {
        return;
    };
    setup(&db, &PG_DDL).await;
    battery(&db).await.unwrap();
}
