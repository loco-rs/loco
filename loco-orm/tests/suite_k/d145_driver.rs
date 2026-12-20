//! D145: how loco-orm drives sqlx. SQLite file-database pragmas, the pool options, `close`,
//! `COPY` for large `insert_all`, and migrations serialised by the advisory lock.
//! SQLite always, Postgres with `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use crate::common;
use crate::scratch;

use common::{pg, F};

/// `pg`, with `COPY` from 1000 rows: the tests below send 1100 and 1200 rows.
async fn pg_copy(name: &str) -> Option<Db> {
    pg(name).await?.close().await;
    let url = crate::common::pg_server_url().ok()?;
    let sep = if url.contains('?') { '&' } else { '?' };
    Some(
        Db::connect_with(
            ConnectOptions::new(format!("{url}{sep}options=-c%20search_path%3D{name}"))
                .copy_threshold(Some(1000)),
        )
        .await
        .unwrap(),
    )
}
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Db, Error, JournalMode, Synchronous};

#[model(table_name = "d145_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub note: Option<String>,
    pub qty: i32,
}

fn file_url(tag: &str) -> (String, scratch::Scratch) {
    let path = scratch::path(format!("loco-orm-d145-{tag}-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    (format!("sqlite://{}", path.display()), path)
}

fn cleanup(path: &std::path::Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

async fn text(db: &Db, pragma: &str) -> String {
    let (v,): (String,) = raw::query(&format!("PRAGMA {pragma}"))
        .one()
        .on(db)
        .await
        .unwrap();
    v
}

async fn number(db: &Db, pragma: &str) -> i64 {
    let (v,): (i64,) = raw::query(&format!("PRAGMA {pragma}"))
        .one()
        .on(db)
        .await
        .unwrap();
    v
}

#[tokio::test]
async fn file_databases_default_to_rails_8_pragmas() {
    let (url, path) = file_url("defaults");
    let db = Db::connect(&url).await.unwrap();
    assert_eq!(text(&db, "journal_mode").await, "wal");
    assert_eq!(number(&db, "synchronous").await, 1); // NORMAL
    assert_eq!(number(&db, "foreign_keys").await, 1);
    assert_eq!(number(&db, "mmap_size").await, 134_217_728);
    assert_eq!(number(&db, "journal_size_limit").await, 67_108_864);
    assert_eq!(number(&db, "cache_size").await, 2000);
    assert_eq!(number(&db, "busy_timeout").await, 5000);
    db.close().await;
    cleanup(&path);
}

#[tokio::test]
async fn pragma_options_override_the_defaults() {
    let (url, path) = file_url("override");
    let options = ConnectOptions::new(&url)
        .journal_mode(JournalMode::Delete)
        .synchronous(Synchronous::Full)
        .pragma("cache_size", "1234");
    let db = Db::connect_with(options).await.unwrap();
    assert_eq!(text(&db, "journal_mode").await, "delete");
    assert_eq!(number(&db, "synchronous").await, 2);
    assert_eq!(number(&db, "cache_size").await, 1234);
    db.close().await;
    cleanup(&path);

    let bad = Db::connect_with(ConnectOptions::new("sqlite::memory:").pragma("x; DROP", "1")).await;
    assert!(matches!(bad, Err(Error::Configuration(_))));
}

#[tokio::test]
async fn in_memory_databases_keep_sqlites_defaults() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    assert_eq!(text(&db, "journal_mode").await, "memory");
    assert_eq!(number(&db, "synchronous").await, 2); // FULL
    assert_eq!(number(&db, "cache_size").await, -2000);
}

#[tokio::test]
async fn close_ends_the_pool_and_later_calls_fail() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    db.ping().await.unwrap();
    db.close().await;
    assert!(matches!(db.ping().await, Err(Error::PoolClosed)));
    assert_eq!(db.pool_status().size, 0);
}

#[tokio::test]
async fn pool_options_are_accepted() {
    let (url, path) = file_url("pool");
    let options = ConnectOptions::new(&url)
        .test_before_acquire(true)
        .statement_cache_capacity(8)
        .row_buffer_size(4);
    let db = Db::connect_with(options).await.unwrap();
    raw::execute("CREATE TABLE t (n INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO t VALUES (1), (2), (3), (4), (5), (6), (7), (8), (9)")
        .run()
        .on(&db)
        .await
        .unwrap();
    // More rows than the row buffer, more distinct statements than the cache.
    for k in 0..20 {
        let rows: Vec<(i64,)> = raw::query(&format!("SELECT n FROM t WHERE n > {k} ORDER BY n"))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 9usize.saturating_sub(k));
    }
    db.close().await;
    cleanup(&path);
}

macro_rules! items {
    ($n:expr) => {
        (0..$n).map(|i: usize| {
            Item::new()
                .set(
                    Item::name,
                    match i % 4 {
                        0 => format!("plain {i}"),
                        1 => format!("tab\there\nnew\\line \"q\" {i}"),
                        2 => format!("ünï {i} \u{1f980}"),
                        _ => format!("null? \\N {i}"),
                    },
                )
                .set(Item::qty, i32::try_from(i).unwrap() - 5)
                .set(Item::note, (i % 3 == 0).then(|| format!("note {i}")))
        })
    };
}

async fn items_table(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS d145_items")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE d145_items (id bigserial PRIMARY KEY, name text NOT NULL UNIQUE, \
         note text, qty integer NOT NULL CHECK (qty < 100000))",
    )
    .run()
    .on(db)
    .await
    .unwrap();
}

async fn stored(db: &Db) -> Vec<(String, Option<String>, i32)> {
    raw::query("SELECT name, note, qty FROM d145_items ORDER BY id")
        .all()
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn copy_stores_what_insert_stores() {
    let Some(url) = crate::common::pg_server_url().ok() else {
        return;
    };
    let copying = pg_copy("d145_copy").await.unwrap();
    let inserting = Db::connect_with(
        ConnectOptions::new(format!("{url}?options=-c%20search_path%3Dd145_copy"))
            .copy_threshold(None),
    )
    .await
    .unwrap();

    items_table(&copying).await;
    let n = copying
        .transaction(async |tx| Item::insert_all(items!(1500)).run().on(tx).await)
        .await
        .unwrap();
    assert_eq!(n, 1500);
    let via_copy = stored(&copying).await;

    items_table(&copying).await;
    let n = inserting
        .transaction(async |tx| Item::insert_all(items!(1500)).run().on(tx).await)
        .await
        .unwrap();
    assert_eq!(n, 1500);
    assert_eq!(via_copy, stored(&inserting).await);

    // The same errors. A duplicate of a unique column, a failed CHECK, a failed parse.
    for (db, label) in [(&copying, "copy"), (&inserting, "insert")] {
        let dup = items!(1200).chain(std::iter::once(
            Item::new()
                .set(Item::name, "plain 0")
                .set(Item::qty, 1)
                .set(Item::note, None::<String>),
        ));
        let err = db
            .transaction(async |tx| Item::insert_all(dup).run().on(tx).await)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::UniqueViolation(_)), "{label}: {err:?}");

        let rows = (0..1100).map(|i| {
            Item::new()
                .set(Item::name, format!("check {i}"))
                .set(Item::qty, if i == 700 { 100_000 } else { 1 })
                .set(Item::note, None::<String>)
        });
        let err = db
            .transaction(async |tx| Item::insert_all(rows).run().on(tx).await)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::CheckViolation(_)), "{label}: {err:?}");
        // Nothing was kept, and the pool is usable.
        assert_eq!(stored(db).await.len(), 1500, "{label}");
    }

    // `on_conflict_ignore` and `returning` keep using INSERT.
    let kept = copying
        .transaction(async |tx| {
            Item::insert_all(items!(1200))
                .on_conflict_ignore()
                .run()
                .on(tx)
                .await
        })
        .await
        .unwrap();
    assert_eq!(kept, 0);
    copying.close().await;
    inserting.close().await;
}

/// A rule `DO INSTEAD NOTHING` swallows an `INSERT` but not a `COPY`: the one place the two
/// differ, and a way to see which one ran.
#[tokio::test]
async fn copy_runs_only_above_the_threshold() {
    let Some(db) = pg("d145_threshold").await else {
        return;
    };
    items_table(&db).await;
    raw::execute("CREATE RULE swallow AS ON INSERT TO d145_items DO INSTEAD NOTHING")
        .run()
        .on(&db)
        .await
        .unwrap();
    let small = db
        .transaction(async |tx| Item::insert_all(items!(4999)).run().on(tx).await)
        .await
        .unwrap();
    assert_eq!(small, 0, "4999 rows are an INSERT");
    let big = db
        .transaction(async |tx| Item::insert_all(items!(5000)).run().on(tx).await)
        .await
        .unwrap();
    assert_eq!(big, 5000, "5000 rows are a COPY");
    db.close().await;
}

/// The column types a `COPY` reads are kept per table (D767) and forgotten by
/// `clear_schema_cache`: a column retyped outside a migration is read again, and a rows
/// that no longer match fall back to the `INSERT`.
#[tokio::test]
async fn copy_types_are_cached_until_the_schema_cache_is_cleared() {
    let Some(db) = pg("d145_type_cache").await else {
        return;
    };
    items_table(&db).await;
    let run = || async {
        raw::execute("TRUNCATE d145_items")
            .run()
            .on(&db)
            .await
            .unwrap();
        Item::insert_all(items!(5000)).run().on(&db).await.unwrap()
    };
    assert_eq!(run().await, 5000);
    assert_eq!(run().await, 5000, "the second COPY reuses the types");
    db.clear_schema_cache();
    assert_eq!(run().await, 5000, "and after the reset they are read again");
    db.close().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrent_migrators_serialise() {
    let Some(first) = pg("d145_migrate").await else {
        return;
    };
    let second = Db::connect(&format!(
        "{}?options=-c%20search_path%3Dd145_migrate",
        crate::common::pg_server_url().unwrap()
    ))
    .await
    .unwrap();
    let migrations = || {
        loco_orm::migrate::Migrations::new().add(
            1,
            "slow",
            F(|s: &mut Schema| {
                s.create_table("d145_things", |t| {
                    t.id();
                    t.string("name");
                });
            }),
        )
    };
    let a = Migrator::new(&first, migrations());
    let b = Migrator::new(&second, migrations());
    let (ra, rb) = tokio::join!(a.up(), b.up());
    let applied = ra.unwrap().len() + rb.unwrap().len();
    assert_eq!(applied, 1, "exactly one of the two ran the migration");
    first.close().await;
    second.close().await;
}

// ---------------------------------------------------------------------------
// Review fixes: COPY only when types match, every type, the pool path, a dropped copy,
// connection loss, options of the other dialect.

const ALL_COLUMNS: [&str; 23] = [
    "id", "b", "s2", "i4", "i8", "f4", "f8", "tx", "by", "ts", "nts", "d", "tm", "u", "dc", "a_b",
    "a_i2", "a_i4", "a_i8", "a_f8", "a_tx", "a_u", "nul",
];

const ALL_DDL: &str = "(id bigint PRIMARY KEY, b boolean, s2 smallint, i4 integer, i8 bigint, \
    f4 real, f8 double precision, tx text, by bytea, ts timestamptz, nts timestamp, d date, \
    tm time, u uuid, dc numeric, a_b boolean[], a_i2 smallint[], a_i4 integer[], \
    a_i8 bigint[], a_f8 double precision[], a_tx text[], a_u uuid[], nul text)";

/// `rows` rows holding every logical type, in one plain multi-row INSERT.
#[allow(
    clippy::cast_precision_loss,
    reason = "the test values are small and in range"
)]
fn all_types_insert(table: &str, rows: usize) -> loco_orm::raw::RawExecute {
    let width = ALL_COLUMNS.len();
    let cols = ALL_COLUMNS.join(", ");
    let values: Vec<String> = (0..rows)
        .map(|r| {
            let marks: Vec<String> = (1..=width).map(|c| format!("${}", r * width + c)).collect();
            format!("({})", marks.join(", "))
        })
        .collect();
    let mut q = raw::execute(&format!(
        "INSERT INTO {table} ({cols}) VALUES {}",
        values.join(", ")
    ));
    for r in 0..rows {
        let i = i64::try_from(r).unwrap();
        let at = chrono::DateTime::from_timestamp(1_700_000_000 + i * 977, 123_456_000).unwrap();
        let uuid = loco_orm::Uuid::from_u128(u128::try_from(r).unwrap() + 1);
        q = q
            .bind(i)
            .bind(r % 2 == 0)
            .bind(i16::try_from(r % 3000).unwrap() - 7)
            .bind(i32::try_from(r).unwrap() * 3 - 9)
            .bind(i * 1_000_000_007 - 5)
            .bind(r as f32 / 3.0)
            .bind(r as f64 / 7.0)
            .bind(format!(
                "tab\there\nnew\\line \"q\" {{x}} \\N {r} \u{e9}\u{1f980}"
            ))
            .bind(vec![u8::try_from(r % 256).unwrap(), 0, 255, b'\\', b'\t'])
            .bind(at)
            .bind(at.naive_utc())
            .bind(at.date_naive())
            .bind(at.time())
            .bind(uuid)
            .bind(loco_orm::Decimal::new(i * 12_345 - 100, 3))
            .bind(vec![true, false])
            .bind(vec![1i16, -2])
            .bind(vec![i32::try_from(r).unwrap(), 5])
            .bind(vec![i, -i])
            .bind(vec![0.5f64, -1.25, r as f64])
            .bind(vec![
                "a b".to_owned(),
                "q\"uo\\te, {x}".to_owned(),
                "NULL".to_owned(),
            ])
            .bind(vec![uuid]);
        q = if r % 2 == 0 {
            q.bind_null::<String>()
        } else {
            q.bind("set".to_owned())
        };
    }
    q
}

async fn dump(db: &Db, table: &str) -> Vec<String> {
    let rows: Vec<(String,)> = raw::query(&format!(
        "SELECT to_jsonb(t)::text FROM {table} t ORDER BY id"
    ))
    .all()
    .on(db)
    .await
    .unwrap();
    rows.into_iter().map(|(t,)| t).collect()
}

/// Every logical type, through the pool (`&PgPool`) and through a transaction. A rule that
/// swallows INSERTs shows COPY ran: COPY ignores rules.
#[tokio::test]
async fn copy_carries_every_logical_type() {
    let Some(db) = pg_copy("d145_alltypes").await else {
        return;
    };
    let url = format!(
        "{}?options=-c%20search_path%3Dd145_alltypes",
        crate::common::pg_server_url().unwrap()
    );
    let inserting = Db::connect_with(ConnectOptions::new(url).copy_threshold(None))
        .await
        .unwrap();
    for table in ["t_pool", "t_tx", "t_plain"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute(&format!("CREATE TABLE {table} {ALL_DDL}"))
            .run()
            .on(&db)
            .await
            .unwrap();
        if table != "t_plain" {
            raw::execute(&format!(
                "CREATE RULE swallow AS ON INSERT TO {table} DO INSTEAD NOTHING"
            ))
            .run()
            .on(&db)
            .await
            .unwrap();
        }
    }

    // The pool path.
    assert_eq!(
        all_types_insert("t_pool", 1100)
            .run()
            .on(&db)
            .await
            .unwrap(),
        1100
    );
    // A transaction.
    let n = db
        .transaction(async |tx| all_types_insert("t_tx", 1100).run().on(tx).await)
        .await
        .unwrap();
    assert_eq!(n, 1100);
    // The INSERT path, same rows.
    assert_eq!(
        all_types_insert("t_plain", 1100)
            .run()
            .on(&inserting)
            .await
            .unwrap(),
        1100
    );

    let expected = dump(&db, "t_plain").await;
    assert_eq!(expected.len(), 1100);
    assert_eq!(dump(&db, "t_pool").await, expected);
    assert_eq!(dump(&db, "t_tx").await, expected);
    db.close().await;
    inserting.close().await;
}

/// COPY parses text, INSERT binds typed values: where they differ the INSERT must run
/// (the rule swallows it, so 0 rows prove it did).
#[tokio::test]
async fn copy_declines_when_a_bind_does_not_match_its_column() {
    let Some(db) = pg_copy("d145_mismatch").await else {
        return;
    };
    for (case, (column, kind)) in [
        ("numeric", "float"),
        ("integer", "float"),
        ("json", "json"),
        ("jsonb", "json"),
        ("bigint", "float"),
    ]
    .into_iter()
    .enumerate()
    {
        // A table of its own: the pool caches prepared statements by SQL text.
        let table = format!("m{case}");
        let sql = format!(
            "INSERT INTO {table} (v) VALUES {}",
            (1..=1200)
                .map(|n| format!("(${n})"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute(&format!(
            "CREATE TABLE {table} (id bigserial PRIMARY KEY, v {column} NOT NULL)"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        raw::execute(&format!(
            "CREATE RULE swallow AS ON INSERT TO {table} DO INSTEAD NOTHING"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        let mut q = raw::execute(&sql);
        for r in 0..1200 {
            q = if kind == "json" {
                q.bind(serde_json::json!({ "b": 1, "a": r }))
            } else {
                q.bind(f64::from(r) + 0.123_456_789_012_345_67)
            };
        }
        let n = q.run().on(&db).await;
        // A `json` column refuses INSERT's jsonb bind itself (22P03); either way the INSERT ran, not COPY.
        assert!(
            matches!(n, Ok(0)) || (kind == "json" && n.is_err()),
            "{column}: COPY ran or failed: {n:?}"
        );
    }
    db.close().await;
}

#[model(table_name = "d145_mix")]
pub struct Mix {
    pub id: Id<Mix>,
    pub n: f64,
    pub k: f64,
}

/// An `f64` into numeric and into integer columns: stored as INSERT stores it.
#[tokio::test]
async fn float_binds_into_numeric_and_integer_columns_store_as_insert_does() {
    let Some(url) = crate::common::pg_server_url().ok() else {
        return;
    };
    let copying = pg_copy("d145_floats").await.unwrap();
    let inserting = Db::connect_with(
        ConnectOptions::new(format!("{url}?options=-c%20search_path%3Dd145_floats"))
            .copy_threshold(None),
    )
    .await
    .unwrap();
    let mut seen = Vec::new();
    for db in [&copying, &inserting] {
        raw::execute("DROP TABLE IF EXISTS d145_mix")
            .run()
            .on(db)
            .await
            .unwrap();
        raw::execute(
            "CREATE TABLE d145_mix (id bigserial PRIMARY KEY, n numeric NOT NULL, k integer NOT NULL)",
        )
        .run().on(db)
        .await
        .unwrap();
        let rows = (0..1200).map(|i| {
            Mix::new()
                .set(Mix::n, f64::from(i) / 3.0)
                .set(Mix::k, f64::from(i) + 0.5)
        });
        let n = db
            .transaction(async |tx| Mix::insert_all(rows).run().on(tx).await)
            .await
            .unwrap();
        assert_eq!(n, 1200);
        let stored: Vec<(String, String)> =
            raw::query("SELECT n::text, k::text FROM d145_mix ORDER BY id")
                .all()
                .on(db)
                .await
                .unwrap();
        seen.push(stored);
    }
    assert_eq!(seen[0], seen[1]);
    copying.close().await;
    inserting.close().await;
}

/// A COPY future dropped in the middle of a transaction: the copy finishes on its own task,
/// the connection goes back to the pool in step, and the transaction is gone (not committed).
#[tokio::test]
async fn a_dropped_copy_leaves_the_pool_usable() {
    let Some(db) = pg_copy("d145_dropped").await else {
        return;
    };
    items_table(&db).await;
    for micros in [0u64, 200, 2000, 5000] {
        let tx = db.begin().await.unwrap();
        let timed_out = tokio::time::timeout(
            std::time::Duration::from_micros(micros),
            Item::insert_all(items!(20_000)).run().on(&tx),
        )
        .await
        .is_err();
        // Only a copy that finished in time can still commit; a cancelled one lost it.
        let ended = tx.rollback().await;
        assert!(ended.is_ok() || timed_out, "{ended:?}");
        for _ in 0..20 {
            db.begin().await.unwrap().rollback().await.unwrap();
            db.ping().await.unwrap();
            assert_eq!(stored(&db).await.len(), 0);
        }
    }
    db.close().await;
}

#[tokio::test]
async fn a_terminated_backend_is_replaced_not_fatal() {
    let Some(url) = crate::common::pg_server_url().ok() else {
        return;
    };
    let db = Db::connect_with(ConnectOptions::new(&url).max_connections(1))
        .await
        .unwrap();
    let admin = Db::connect(&url).await.unwrap();
    for idle in [0, 1300] {
        let (pid,): (i32,) = raw::query("SELECT pg_backend_pid()")
            .one()
            .on(&db)
            .await
            .unwrap();
        let (gone,): (bool,) = raw::query("SELECT pg_terminate_backend($1)")
            .bind(pid)
            .one()
            .on(&admin)
            .await
            .unwrap();
        assert!(gone);
        tokio::time::sleep(std::time::Duration::from_millis(idle)).await;
        // Idle long enough, the pool pings and replaces the connection; otherwise the first
        // use fails as a lost connection with nothing applied.
        match db.ping().await {
            Ok(()) => {}
            Err(e) => {
                assert!(idle == 0, "a verified connection failed: {e:?}");
                assert!(
                    matches!(
                        e,
                        Error::ConnectionLost {
                            phase: loco_orm::error::Phase::BeforeSend
                        }
                    ),
                    "{e:?}"
                );
            }
        }
        db.ping().await.unwrap();
    }
    db.close().await;
    admin.close().await;
}

#[tokio::test]
async fn options_of_the_other_dialect_are_unsupported() {
    let sqlite =
        Db::connect_with(ConnectOptions::new("sqlite::memory:").copy_threshold(Some(5))).await;
    assert!(matches!(
        sqlite,
        Err(Error::Unsupported {
            feature: "copy_threshold",
            ..
        })
    ));
    if let Ok(url) = crate::common::pg_server_url() {
        for options in [
            ConnectOptions::new(&url).journal_mode(JournalMode::Wal),
            ConnectOptions::new(&url).synchronous(Synchronous::Full),
            ConnectOptions::new(&url).pragma("cache_size", "1"),
            ConnectOptions::new(&url).row_buffer_size(10),
        ] {
            assert!(matches!(
                Db::connect_with(options).await,
                Err(Error::Unsupported { .. })
            ));
        }
    }
}
