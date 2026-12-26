//! How many allocations one statement costs, on both databases. The bounds sit a little above what the code
//! does today, so a copy or a box added per statement, per value or per row fails here.
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code")]

#[path = "w4_support/common.rs"]
mod common;

use loco_orm::{prelude::*, raw, transaction, Db};
use std::future::Future;

#[model(table_name = "alloc_items", timestamps)]
pub struct Item {
    pub id: Id<Item>,
    pub user_id: i64,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

const ROWS: u64 = 1000;

/// More runs than SQLite statements are sent to the worker for after one was interrupted, which
/// happens on a busy machine.
const RUNS: u64 = 40;

/// Allocations of the cheapest of some runs of `work`, after some that fill the caches.
fn count<F: Future>(runtime: &tokio::runtime::Runtime, work: impl FnMut() -> F) -> u64 {
    least(runtime, work, |info| info.count_total)
}

fn least<F: Future>(
    runtime: &tokio::runtime::Runtime,
    mut work: impl FnMut() -> F,
    of: impl Fn(allocation_counter::AllocationInfo) -> u64,
) -> u64 {
    for _ in 0..5 {
        runtime.block_on(work());
    }
    (0..RUNS)
        .map(|_| {
            of(allocation_counter::measure(|| {
                runtime.block_on(work());
            }))
        })
        .min()
        .unwrap()
}

/// The bounds of one database.
struct Bounds {
    find: u64,
    create: u64,
    update: u64,
    /// Five creates in a transaction.
    block: u64,
    /// For each row of a bulk insert, times ten.
    bulk_row_tenths: u64,
    /// What a hook that writes the statement's log line adds to a find, a create and a row (times ten).
    logged: [u64; 3],
    /// The most bytes held at once by a read of [`ROWS`] rows, for each of them.
    held: u64,
}

/// What a request log makes of a statement.
fn log(event: &loco_orm::exec::StatementEvent<'_>) {
    let line = (
        event.name(),
        event.loggable_sql().len(),
        event.loggable_binds_hiding(|_| false),
    );
    std::hint::black_box(line);
}

fn check(url: &str, id: &str, stamp: &str, bounds: &Bounds) {
    // One thread, so that everything a statement does is counted here.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    // A hook on any database makes the statements of all of them carry a little more. One is set
    // here first, so that a count doesn't depend on which test of this file came before.
    let other = runtime.block_on(Db::connect("sqlite::memory:")).unwrap();
    other.on_statement(|_| {});
    let db = runtime.block_on(async {
        let db = Db::connect(url).await.unwrap();
        for sql in [
            "DROP TABLE IF EXISTS alloc_items".to_owned(),
            format!(
                "CREATE TABLE alloc_items (id {id}, user_id BIGINT NOT NULL, title TEXT NOT NULL, body TEXT, \
                 votes INTEGER NOT NULL DEFAULT 0, created_at {stamp} NOT NULL, updated_at {stamp} NOT NULL)"
            ),
        ] {
            raw::execute(&sql).run().on(&db).await.unwrap();
        }
        db
    });
    let first = runtime.block_on(async { create(&db).await });
    let find = count(&runtime, || async {
        Item::find(first.id).on(&db).await.unwrap()
    });
    let created = count(&runtime, || create(&db));
    let update = count(&runtime, || async {
        let votes = Item::find(first.id).on(&db).await.unwrap();
        let next = votes.votes + 1;
        votes
            .change()
            .set(Item::votes, next)
            .update()
            .on(&db)
            .await
            .unwrap()
    }) - find;
    let block = count(&runtime, || {
        db.scope_with(|| async {
            transaction(async |_| {
                for i in 0..5 {
                    Item::new()
                        .set(Item::user_id, 7)
                        .set(Item::title, format!("title {i}"))
                        .set(Item::body, Some("body".to_owned()))
                        .create()
                        .await?;
                }
                Ok::<(), loco_orm::Error>(())
            })
            .await
            .unwrap();
        })
    });
    let bulk = count(&runtime, || insert_all(&db));
    let list = || async {
        let items = Item::query().order(Item::id.desc()).limit(ROWS);
        assert_eq!(items.all().on(&db).await.unwrap().len() as u64, ROWS);
    };
    let held = least(&runtime, list, |info| info.bytes_max) / ROWS;
    db.on_statement(log);
    let logged_find = count(&runtime, || async {
        Item::find(first.id).on(&db).await.unwrap()
    }) - find;
    let logged_create = count(&runtime, || create(&db)) - created;
    let logged_bulk = (count(&runtime, || insert_all(&db)) - bulk) * 10 / ROWS;
    let logged = [logged_find, logged_create, logged_bulk];
    runtime.block_on(async {
        raw::execute("DROP TABLE alloc_items")
            .run()
            .on(&db)
            .await
            .unwrap();
        db.close().await;
    });
    let bulk = bulk * 10 / ROWS;
    let found =
        format!("find {find}, create {created}, update {update}, block {block}, row {bulk}/10, logged {logged:?}, held {held}");
    eprintln!("{}: {found}", url.split(':').next().unwrap_or_default());
    assert!(
        find <= bounds.find
            && created <= bounds.create
            && update <= bounds.update
            && block <= bounds.block
            && bulk <= bounds.bulk_row_tenths
            && held <= bounds.held
            && logged
                .iter()
                .zip(&bounds.logged)
                .all(|(n, bound)| n <= bound),
        "{found}"
    );
}

async fn create(db: &Db) -> Item {
    Item::new()
        .set(Item::user_id, 7)
        .set(Item::title, "title".to_owned())
        .set(Item::body, Some("body".to_owned()))
        .create()
        .on(db)
        .await
        .unwrap()
}

async fn insert_all(db: &Db) {
    let n = Item::insert_all((0..ROWS).map(|i| {
        Item::new()
            .set(Item::user_id, 7)
            .set(Item::title, format!("title {i}"))
            .set(Item::body, Some("body".to_owned()))
    }))
    .run()
    .on(db)
    .await;
    assert_eq!(n.unwrap(), ROWS);
}

#[test]
fn sqlite_statements_allocate_little() {
    let file = std::env::temp_dir().join(format!("loco_orm_allocs_{}.sqlite", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", file.display());
    check(
        &url,
        "INTEGER PRIMARY KEY",
        "TEXT",
        &Bounds {
            find: 10,
            create: 17,
            update: 11,
            block: if cfg!(loco_orm_sqlite_worker) {
                157
            } else {
                101
            },
            bulk_row_tenths: 40,
            logged: [5, 9, 20],
            held: 300,
        },
    );
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", file.display()));
    }
}

#[test]
fn postgres_statements_allocate_little() {
    let Ok(url) = common::pg_url() else {
        eprintln!("alloc_counts: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    check(
        &url,
        "BIGINT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY",
        "TIMESTAMPTZ",
        &Bounds {
            find: 11,
            create: 19,
            update: 17,
            block: 120,
            bulk_row_tenths: 40,
            logged: [5, 9, 20],
            held: 300,
        },
    );
}

/// SQLite counts its memory under one lock of the process. With the count off, a heap limit that
/// nothing fits in is no limit.
#[test]
fn sqlite_does_not_count_its_memory() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        for sql in [
            "PRAGMA hard_heap_limit = 1",
            "CREATE TABLE held AS SELECT zeroblob(100000) AS b",
        ] {
            raw::execute(sql).run().on(&db).await.unwrap();
        }
    });
}

#[model(table_name = "alloc_hooked", callbacks)]
pub struct Hooked {
    pub id: Id<Hooked>,
    pub votes: i32,
}

impl Callbacks for Hooked {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_save(|_| Ok(()));
    }
}

/// The hooks a model leaves at their defaults cost a write nothing, once they have run.
#[test]
fn a_write_with_a_callback_allocates_little() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let db = runtime.block_on(async {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        raw::execute("CREATE TABLE alloc_hooked (id INTEGER PRIMARY KEY, votes INTEGER NOT NULL)")
            .run()
            .on(&db)
            .await
            .unwrap();
        db
    });
    let create = || async {
        let row = Hooked::new().set(Hooked::votes, 1).create().on(&db).await;
        row.unwrap()
    };
    let created = count(&runtime, create);
    let updated = count(&runtime, || async {
        let row = create().await.change().set(Hooked::votes, 2);
        row.update().on(&db).await.unwrap()
    }) - created;
    let destroyed = count(&runtime, || async {
        create().await.destroy().on(&db).await.unwrap()
    }) - created;
    let found = format!("create {created}, update {updated}, destroy {destroyed}");
    eprintln!("{found}");
    assert!(created <= 40 && updated <= 40 && destroyed <= 38, "{found}");
}
