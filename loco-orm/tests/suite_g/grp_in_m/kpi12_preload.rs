//! KPI 12 preload coverage (D929): nested, filtered and counted preloads, with soft-deleted,
//! missing (null) and empty (zero-row) inputs, in the contexts that matter for connection
//! handling. SQLite always; PostgreSQL when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Isolation, TxOptions};

#[model(table_name = "kp_shops")]
#[has_many(items: Item)]
#[has_one(card: Card)]
pub struct Shop {
    pub id: Id<Shop>,
    pub owner: String,
    pub name: String,
}

#[model(table_name = "kp_items")]
#[belongs_to(shop: Shop)]
#[has_many(notes: Note)]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Id<Shop>,
    pub name: String,
    pub price: i64,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table_name = "kp_notes")]
#[belongs_to(item: Item)]
pub struct Note {
    pub id: Id<Note>,
    pub item_id: Id<Item>,
    pub body: String,
}

#[model(table_name = "kp_cards")]
#[belongs_to(shop: Shop)]
pub struct Card {
    pub id: Id<Card>,
    pub shop_id: Id<Shop>,
    pub label: String,
}

fn ddl(sqlite: bool) -> Vec<String> {
    let (pk, int, text, ts) = if sqlite {
        (
            "INTEGER PRIMARY KEY AUTOINCREMENT",
            "INTEGER",
            "TEXT",
            "TEXT",
        )
    } else {
        ("bigserial PRIMARY KEY", "bigint", "text", "timestamptz")
    };
    vec![
        format!("CREATE TABLE kp_shops (id {pk}, owner {text} NOT NULL, name {text} NOT NULL)"),
        format!("CREATE TABLE kp_items (id {pk}, shop_id {int} NOT NULL REFERENCES kp_shops(id), name {text} NOT NULL, price {int} NOT NULL, deleted_at {ts})"),
        format!("CREATE TABLE kp_notes (id {pk}, item_id {int} NOT NULL REFERENCES kp_items(id), body {text} NOT NULL)"),
        format!("CREATE TABLE kp_cards (id {pk}, shop_id {int} NOT NULL REFERENCES kp_shops(id), label {text} NOT NULL)"),
    ]
}

trait Pre: Writes<Shop> + Writes<Item> + Writes<Note> + Writes<Card> + Executor {}
impl<E> Pre for E where E: Writes<Shop> + Writes<Item> + Writes<Note> + Writes<Card> + Executor {}

fn names<'a>(it: impl IntoIterator<Item = &'a Item>) -> Vec<&'a str> {
    it.into_iter().map(|i| i.name.as_str()).collect()
}

/// Nested, filtered and counted preloads over fanout, soft-deleted, null and zero-row inputs.
async fn battery(ex: &impl Pre, owner: &str) -> Result<()> {
    let mine = || Shop::query().filter(Shop::owner.eq(owner)).order(Shop::id);

    let s1 = Shop::new()
        .set(Shop::owner, owner)
        .set(Shop::name, "s1")
        .create()
        .on(ex)
        .await?;
    let s2 = Shop::new()
        .set(Shop::owner, owner)
        .set(Shop::name, "s2")
        .create()
        .on(ex)
        .await?; // no items, no card
    let s3 = Shop::new()
        .set(Shop::owner, owner)
        .set(Shop::name, "s3")
        .create()
        .on(ex)
        .await?;
    let mut ids = Vec::new();
    for (n, p) in [("a", 30), ("b", 20), ("c", 10)] {
        ids.push(
            Item::new()
                .set(Item::shop_id, s1.id)
                .set(Item::name, n)
                .set(Item::price, p)
                .create()
                .on(ex)
                .await?,
        );
    }
    let d = Item::new()
        .set(Item::shop_id, s3.id)
        .set(Item::name, "d")
        .set(Item::price, 5)
        .create()
        .on(ex)
        .await?;
    for (i, body) in [(0, "n1"), (0, "n2"), (1, "n3")] {
        Note::new()
            .set(Note::item_id, ids[i].id)
            .set(Note::body, body)
            .create()
            .on(ex)
            .await?;
    }
    Card::new()
        .set(Card::shop_id, s1.id)
        .set(Card::label, "gold")
        .create()
        .on(ex)
        .await?;
    // preload.with soft: `c` is soft-deleted
    ids[2].clone().destroy().on(ex).await?;

    // preload.with (list, null, rows): s1 two live items, s2 none, s3 one; the card is null on s2
    let shops = mine()
        .includes(Shop::items.order(Item::name))
        .includes(Shop::card)
        .all()
        .on(ex)
        .await?;
    assert_eq!(names(shops[0].items()), ["a", "b"]);
    assert!(shops[1].items().is_empty());
    assert_eq!(names(shops[2].items()), ["d"]);
    assert_eq!(shops[0].card().map(|c| c.label.as_str()), Some("gold"));
    assert!(shops[1].card().is_none());

    // preload.with soft: with_deleted and only_deleted
    let shops = mine()
        .includes(Shop::items.with_deleted().order(Item::name))
        .all()
        .on(ex)
        .await?;
    assert_eq!(names(shops[0].items()), ["a", "b", "c"]);
    let shops = mine()
        .includes(Shop::items.only_deleted())
        .all()
        .on(ex)
        .await?;
    assert_eq!(names(shops[0].items()), ["c"]);
    assert!(shops[2].items().is_empty());

    // preload.nested (fanout, rows): notes under items under shops
    let shops = mine()
        .includes(
            Shop::items
                .order(Item::name)
                .includes(Item::notes.order(Note::id)),
        )
        .all()
        .on(ex)
        .await?;
    let notes = |i: usize| -> Vec<&str> {
        shops[0].items()[i]
            .notes()
            .iter()
            .map(|n| n.body.as_str())
            .collect()
    };
    assert_eq!(notes(0), ["n1", "n2"]);
    assert_eq!(notes(1), ["n3"]);
    assert!(shops[2].items()[0].notes().is_empty());

    // preload.filtered (tree, sort): a condition and an order on the relation
    let shops = mine()
        .includes(
            Shop::items
                .filter(Item::price.gt(15))
                .order(Item::price.desc()),
        )
        .all()
        .on(ex)
        .await?;
    assert_eq!(names(shops[0].items()), ["a", "b"]);
    assert!(shops[2].items().is_empty());
    let shops = mine()
        .includes(Shop::items.filter(Item::price.lt(25)).order(Item::price))
        .all()
        .on(ex)
        .await?;
    assert_eq!(names(shops[0].items()), ["b"]);
    assert_eq!(names(shops[2].items()), ["d"]);

    // preload.filtered (page): the preload follows the page of parents
    let page = mine()
        .limit(2)
        .includes(Shop::items.order(Item::name))
        .all()
        .on(ex)
        .await?;
    assert_eq!(page.len(), 2);
    assert_eq!(names(page[0].items()), ["a", "b"]);

    // preload.count (fanout, soft, rows): related count per parent, live rows only
    assert_eq!(
        mine()
            .filter(Shop::items.related_count().eq(2))
            .ids()
            .on(ex)
            .await?,
        [s1.id]
    );
    assert_eq!(
        mine()
            .filter(Shop::items.related_count().eq(0))
            .ids()
            .on(ex)
            .await?,
        [s2.id]
    );
    assert_eq!(
        mine()
            .filter(Shop::items.related_count().eq(1))
            .ids()
            .on(ex)
            .await?,
        [s3.id]
    );
    let _ = d;
    Ok(())
}

async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12p_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    if name != "stmt" && name != "tz" {
        let db = Db::connect_with(opts(ConnectOptions::new(&url)))
            .await
            .unwrap();
        for s in ddl(true) {
            raw::execute(&s).run().on(&db).await.unwrap();
        }
        out.push(("sqlite", db));
    }
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kp_{name}");
        raw::execute(&format!("DROP SCHEMA IF EXISTS {schema} CASCADE"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        raw::execute(&format!("CREATE SCHEMA {schema}"))
            .run()
            .on(&admin)
            .await
            .unwrap();
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        let db = Db::connect_with(o).await.unwrap();
        for s in ddl(false) {
            raw::execute(&s).run().on(&db).await.unwrap();
        }
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [dir])
}

macro_rules! nest {
    ($ex:expr, $owner:expr;) => { battery($ex, $owner).await };
    ($ex:expr, $owner:expr; $x:ident $($rest:ident)*) => {
        $ex.transaction(async |$x| -> Result<()> { nest!($x, $owner; $($rest)*) }).await
    };
}

#[tokio::test]
async fn pre_pool() {
    for (d, db) in each_db("pool", |o| o).await {
        battery(&db, d).await.unwrap();
    }
}

#[tokio::test]
async fn pre_tx() {
    for (d, db) in each_db("tx", |o| o).await {
        nest!(&db, d; t).unwrap();
    }
}

#[tokio::test]
async fn pre_savepoint_d1() {
    for (d, db) in each_db("sp1", |o| o).await {
        nest!(&db, &format!("{d}t"); t s1).unwrap();
    }
}

#[tokio::test]
async fn pre_savepoint_d2() {
    for (d, db) in each_db("sp2", |o| o).await {
        nest!(&db, &format!("{d}2"); t s1 s2).unwrap();
    }
}

#[tokio::test]
async fn pre_savepoint_d5() {
    for (d, db) in each_db("sp5", |o| o).await {
        nest!(&db, &format!("{d}5"); t s1 s2 s3 s4 s5).unwrap();
    }
}

#[tokio::test]
async fn pre_pool_size_1() {
    for (d, db) in each_db("p1", |o| o.max_connections(1)).await {
        battery(&db, d).await.unwrap();
        nest!(&db, &format!("{d}t"); t s1).unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn pre_rt_current_thread() {
    for (d, db) in each_db("rtc", |o| o).await {
        battery(&db, d).await.unwrap();
        nest!(&db, &format!("{d}t"); t s1).unwrap();
    }
}

// ---- the remaining contexts of the maturity space (D2026)

async fn at_isolation(name: &str, level: Isolation) {
    for (d, db) in each_db(name, |o| o).await {
        if d != "postgres" {
            continue;
        }
        db.transaction_with(
            TxOptions::new().isolation(level),
            async |tx| -> Result<()> { battery(tx, d).await },
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn pre_tx_repeatable_read() {
    at_isolation("rr", Isolation::RepeatableRead).await;
}

#[tokio::test]
async fn pre_tx_serializable() {
    at_isolation("ser", Isolation::Serializable).await;
}

#[tokio::test]
async fn pre_stmt_timeout() {
    let opts = |o: ConnectOptions| o.statement_timeout(Some(std::time::Duration::from_secs(20)));
    for (d, db) in each_db("stmt", opts).await {
        if d != "postgres" {
            continue;
        }
        battery(&db, d).await.unwrap();
        nest!(&db, &format!("{d}t"); t s1).unwrap();
    }
}

#[tokio::test]
async fn pre_sqlite_wal() {
    for (d, db) in each_db("wal", |o| o).await {
        if d != "sqlite" {
            continue;
        }
        let (mode,) = raw::query::<(String,)>("PRAGMA journal_mode = WAL")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(mode, "wal");
        battery(&db, d).await.unwrap();
        nest!(&db, &format!("{d}t"); t s1).unwrap();
    }
}

#[tokio::test]
async fn pre_sqlite_memory() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for s in ddl(true) {
        raw::execute(&s).run().on(&db).await.unwrap();
    }
    battery(&db, "sqlite").await.unwrap();
    nest!(&db, "sqlitet"; t s1).unwrap();
}

#[tokio::test]
async fn pre_pg_schema() {
    for (d, db) in each_db("pgs", |o| o).await {
        if d != "postgres" {
            continue;
        }
        battery(&db, d).await.unwrap();
        let (schema,) = raw::query::<(String,)>("SELECT current_schema()")
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(schema, "kp_pgs");
    }
}

#[tokio::test]
async fn pre_tz_non_utc() {
    let tz = |o: ConnectOptions| {
        o.session_variable(
            "TimeZone",
            loco_orm::SessionValue::Text("Asia/Kolkata".into()),
        )
    };
    for (d, db) in each_db("tz", tz).await {
        if d != "postgres" {
            continue;
        }
        battery(&db, d).await.unwrap();
        nest!(&db, &format!("{d}t"); t s1).unwrap();
    }
}

#[tokio::test]
async fn pre_stmt_cache_evict() {
    for (d, db) in each_db("evict", |o| o.statement_cache_capacity(8)).await {
        for i in 0..200i64 {
            let (n,) = raw::query::<(i64,)>(&format!(
                "SELECT count(*) FROM (SELECT {} AS x) t WHERE x > 0",
                i
            ))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
            assert!(n <= 1);
        }
        battery(&db, d).await.unwrap();
    }
}

async fn concurrent(n: usize, name: &str) {
    for (d, db) in each_db(name, |o| o).await {
        let mut tasks = Vec::new();
        for i in 0..n {
            let db = db.clone();
            let owner = format!("{d}-{i}");
            tasks.push(tokio::spawn(async move {
                battery(&db, &owner).await?;
                db.transaction(async |tx| battery(tx, &format!("{owner}-tx")).await)
                    .await
            }));
        }
        for t in tasks {
            t.await.unwrap().unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pre_conc_2() {
    concurrent(2, "c2").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pre_conc_8() {
    concurrent(8, "c8").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pre_conc_32() {
    concurrent(32, "c32").await;
}

// ---- D2027: the preload battery after a failed statement, and under a cancelled transaction

#[tokio::test]
async fn pre_tx_failed() {
    for (d, db) in each_db("txf", |o| o).await {
        db.transaction(async |tx| -> Result<()> {
            let inner: Result<()> = tx
                .transaction(async |sp| {
                    raw::execute("SELECT * FROM kp_no_such_table")
                        .run()
                        .on(sp)
                        .await?;
                    Ok(())
                })
                .await;
            assert!(inner.is_err());
            battery(tx, d).await
        })
        .await
        .unwrap();
        let outcome: Result<()> = db
            .transaction(async |tx| {
                raw::execute("SELECT * FROM kp_no_such_table")
                    .run()
                    .on(tx)
                    .await?;
                Ok(())
            })
            .await;
        assert!(outcome.is_err());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pre_cancel() {
    for (d, db) in each_db("cancel", |o| o.max_connections(1)).await {
        let owner = format!("{d}c");
        for k in 0..20u32 {
            let mut body = Box::pin(db.transaction(async |tx| -> Result<()> {
                battery(tx, &owner).await?;
                raw::execute("SELECT * FROM kp_no_such_table")
                    .run()
                    .on(tx)
                    .await?;
                Ok(())
            }));
            let mut polls = 0u32;
            std::future::poll_fn(|cx| {
                use std::future::Future;
                if polls >= k {
                    return std::task::Poll::Ready(());
                }
                polls += 1;
                match body.as_mut().poll(cx) {
                    std::task::Poll::Ready(_) => std::task::Poll::Ready(()),
                    std::task::Poll::Pending => {
                        cx.waker().wake_by_ref();
                        std::task::Poll::Pending
                    }
                }
            })
            .await;
            drop(body);
            assert_eq!(
                Shop::filter(Shop::owner.eq(&owner))
                    .count()
                    .on(&db)
                    .await
                    .unwrap(),
                0,
                "{d} k={k}"
            );
        }
        battery(&db, d).await.unwrap();
    }
}
