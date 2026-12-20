//! Writes of unit B7-W (D157): bulk insert and bulk upsert run on the pool (a run that needs
//! several statements opens a transaction of its own), a whole record is a row, and an
//! upsert has `update_all_columns` and one `set` that takes NULL. SQL snapshots and behaviour
//! on SQLite always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §67 is
//! the guide example for these.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use chrono::NaiveDate;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "b7w_parts")]
pub struct Part {
    pub id: Id<Part, i32>,
    pub code: String,
    pub note: Option<String>,
    pub hits: i32,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE b7w_parts (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL UNIQUE, \
     note TEXT, hits INTEGER NOT NULL DEFAULT 0 CHECK (hits >= 0), created_at TEXT, updated_at TEXT)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS b7w_parts",
    "CREATE TABLE b7w_parts (id serial PRIMARY KEY, code text NOT NULL UNIQUE, \
     note text, hits integer NOT NULL DEFAULT 0 CHECK (hits >= 0), created_at timestamp, updated_at timestamp)",
];

const SQLITE_UPSERT: &str = r#"INSERT INTO "b7w_parts" ("code", "note", "hits", "created_at", "updated_at") VALUES (?, ?, ?, ?, ?) ON CONFLICT ("code") DO UPDATE SET "note" = "excluded"."note", "hits" = "excluded"."hits", "updated_at" = (CASE WHEN ("b7w_parts"."note" IS "excluded"."note" AND "b7w_parts"."hits" IS "excluded"."hits") THEN "b7w_parts"."updated_at" ELSE ? END)"#;
const POSTGRES_UPSERT: &str = r#"INSERT INTO "b7w_parts" ("code", "note", "hits", "created_at", "updated_at") VALUES ($1, $2, $3, $4, $5) ON CONFLICT ("code") DO UPDATE SET "note" = "excluded"."note", "hits" = "excluded"."hits", "updated_at" = (CASE WHEN (("b7w_parts"."note" IS NOT DISTINCT FROM "excluded"."note") AND ("b7w_parts"."hits" IS NOT DISTINCT FROM "excluded"."hits")) THEN "b7w_parts"."updated_at" ELSE $6 END)"#;

type Log = Arc<Mutex<Vec<(String, bool)>>>;

/// Every statement the pool sends from now on: its SQL and whether it is `BEGIN`/`COMMIT`/…
fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        sink.lock()
            .unwrap()
            .push((e.sql().to_owned(), e.is_transaction_control()));
    });
    log
}

fn take(log: &Log) -> Vec<(String, bool)> {
    std::mem::take(&mut *log.lock().unwrap())
}

fn controls(seen: &[(String, bool)]) -> Vec<String> {
    seen.iter()
        .filter(|(_, c)| *c)
        .map(|(s, _)| s.to_uppercase())
        .collect()
}

fn writes(seen: &[(String, bool)]) -> usize {
    seen.iter()
        .filter(|(s, c)| !c && s.starts_with("INSERT"))
        .count()
}

/// Three rows set different columns, so they go out as three statements.
type Row = loco_orm::Build<Part>;

/// A row with its two required columns.
fn row(code: &str) -> Row {
    Part::new().set(Part::code, code).set(Part::hits, 0)
}

/// Rows that name the same keys (Rails `insert_all`, D1838), so a run only splits at the bind
/// limit: 20 000 rows are two statements on PostgreSQL and four on SQLite.
fn three_chunks() -> Vec<Row> {
    (0..20_000)
        .map(|i| row(&format!("c{i}")).set(Part::note, "n"))
        .collect()
}

/// One chunk is one statement and no `BEGIN`; three chunks are `BEGIN … COMMIT`; a failing
/// third chunk leaves nothing behind.
async fn insert_many_runs_on_the_pool(db: &Db, log: &Log) -> Result<()> {
    take(log);
    let n = Part::insert_all([row("one"), row("two")])
        .run()
        .on(db)
        .await?;
    assert_eq!(n, 2);
    let seen = take(log);
    assert_eq!((writes(&seen), controls(&seen).len()), (1, 0), "{seen:?}");

    let n = Part::insert_all(three_chunks()).run().on(db).await?;
    assert_eq!(n, 20_000);
    let seen = take(log);
    let marks = controls(&seen);
    assert!(writes(&seen) >= 2, "{seen:?}");
    assert!(
        marks.first().is_some_and(|m| m.starts_with("BEGIN")),
        "{marks:?}"
    );
    assert!(
        marks.last().is_some_and(|m| m.starts_with("COMMIT")),
        "{marks:?}"
    );

    // `returning` and `returning_keys` take the pool as well.
    let rows = Part::insert_all([
        row("r1").set(Part::note, "x"),
        row("r2").set(Part::note, "x"),
    ])
    .returning()
    .on(db)
    .await?;
    assert_eq!(
        rows.iter().map(|p| p.code.as_str()).collect::<Vec<_>>(),
        ["r1", "r2"]
    );
    let keys = Part::insert_all([
        row("k1").set(Part::note, "x"),
        row("k2").set(Part::note, "x"),
    ])
    .returning_keys()
    .on(db)
    .await?;
    assert_eq!(keys.len(), 2);

    // The third chunk breaks the unique index on `code`: the first two are rolled back.
    let before = Part::query().count().on(db).await?;
    let failed = Part::insert_all([
        row("x1").set(Part::note, "n"),
        row("x2").set(Part::note, "n"),
        row("one").set(Part::note, "n"),
    ])
    .run()
    .on(db)
    .await;
    assert!(failed.is_err());
    assert_eq!(Part::query().count().on(db).await?, before);
    assert!(!Part::filter(Part::code.eq("x1")).exists().on(db).await?);

    // Inside a transaction the run joins it: no `BEGIN` of its own.
    take(log);
    db.transaction(async |tx| {
        Part::insert_all(three_chunks())
            .on_conflict_ignore()
            .run()
            .on(tx)
            .await
    })
    .await?;
    let seen = take(log);
    assert_eq!(controls(&seen).len(), 2, "{seen:?}");
    Ok(())
}

/// docs/guide/querying.md §67, verbatim.
async fn guide_67(db: &Db) -> Result<()> {
    Part::insert_all([
        Part::new().set(Part::code, "g1").set(Part::hits, 0),
        Part::new().set(Part::code, "g2").set(Part::hits, 0),
    ])
    .run()
    .on(db)
    .await?;
    let snapshot: Vec<Part> = Part::filter(Part::code.like("g_")).all().on(db).await?;
    Part::filter(Part::code.like("g_"))
        .delete_all()
        .on(db)
        .await?;
    Part::insert_all(snapshot.clone()).run().on(db).await?;
    assert_eq!(
        Part::filter(Part::code.like("g_"))
            .all()
            .on(db)
            .await?
            .len(),
        2
    );
    assert_eq!(
        Part::filter(Part::code.eq("g1")).sole().on(db).await?.id,
        snapshot[0].id
    );
    {
        use loco_orm::excluded;
        Part::upsert(Part::new().set(Part::code, "g1").set(Part::hits, 5))
            .on_conflict(Part::code)
            .set(Part::hits, Part::hits + excluded(Part::hits))
            .set(Part::note, None::<String>)
            .run()
            .on(db)
            .await?;
    }
    assert_eq!(
        Part::filter(Part::code.eq("g1")).sole().on(db).await?.hits,
        5
    );
    Ok(())
}

/// A record is a row: key, timestamps and nullable values as they are held.
async fn insert_many_of_records_keeps_keys_and_timestamps(db: &Db) -> Result<()> {
    let stamp = NaiveDate::from_ymd_opt(2016, 1, 2)
        .unwrap()
        .and_hms_opt(3, 4, 5)
        .unwrap();
    let records = vec![
        Part {
            id: Id::new(900_000),
            code: "rec-a".into(),
            note: None,
            hits: 7,
            created_at: Some(stamp),
            updated_at: Some(stamp),
        },
        Part {
            id: Id::new(900_001),
            code: "rec-b".into(),
            note: Some("kept".into()),
            hits: 8,
            created_at: Some(stamp),
            updated_at: None,
        },
    ];
    let n = Part::insert_all(records.clone()).run().on(db).await?;
    assert_eq!(n, 2);
    let stored = Part::filter(Part::id.ge(Id::<Part, i32>::new(900_000)))
        .order(Part::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(stored, records);
    Ok(())
}

/// More rows than one statement may carry binds: the statements split at the dialect's real
/// limit and run in one transaction; a duplicate in the last chunk undoes the others.
async fn chunks_at_the_bind_limit(db: &Db, log: &Log) -> Result<()> {
    let rows = |dup: bool| {
        (0..25_000).map(move |i| {
            let code = if dup && i == 24_999 {
                "bulk-0".to_owned()
            } else {
                format!("bulk-{i}")
            };
            Part::new().set(Part::code, code).set(Part::hits, i)
        })
    };
    let before = Part::query().count().on(db).await?;
    assert!(Part::insert_all(rows(true)).run().on(db).await.is_err());
    assert_eq!(Part::query().count().on(db).await?, before);
    take(log);
    assert_eq!(Part::insert_all(rows(false)).run().on(db).await?, 25_000);
    let seen = take(log);
    assert!(writes(&seen) >= 2, "{} inserts", writes(&seen));
    assert_eq!(controls(&seen).len(), 2);
    assert_eq!(Part::query().count().on(db).await?, before + 25_000);
    Part::filter(Part::code.like("bulk-%"))
        .delete_all()
        .on(db)
        .await?;
    Ok(())
}

/// A failing later chunk undoes the earlier ones in `returning` and in a bulk upsert.
async fn failed_chunks_roll_back(db: &Db) -> Result<()> {
    let bad = || {
        [
            row("f1").set(Part::note, "n"),
            row("f2").set(Part::note, "n"),
            Part::new()
                .set(Part::code, "f3")
                .set(Part::note, "n")
                .set(Part::hits, -1),
        ]
    };
    assert!(Part::insert_all(bad()).returning().on(db).await.is_err());
    assert!(Part::insert_all(bad())
        .returning_keys()
        .on(db)
        .await
        .is_err());
    let upsert = Part::upsert_all(bad())
        .on_conflict(Part::code)
        .update_all_columns();
    assert!(upsert.run().on(db).await.is_err());
    let upsert = Part::upsert_all(bad())
        .on_conflict(Part::code)
        .update_all_columns();
    assert!(upsert.returning().on(db).await.is_err());
    assert_eq!(Part::filter(Part::code.like("f_")).count().on(db).await?, 0);
    Ok(())
}

/// A query cache over the pool runs bulk writes too, and a write empties it.
async fn cached_pool_runs_bulk_writes(db: &Db) -> Result<()> {
    db.cached(async |cached| -> Result<()> {
        let before = Part::query().count().on(cached).await?;
        assert_eq!(Part::query().count().on(cached).await?, before); // answered from the cache
        let rows = [
            row("ca").set(Part::note, "n"),
            row("cb").set(Part::note, "n"),
            row("cc").set(Part::note, "n"),
        ];
        Part::insert_all(rows).run().on(cached).await?;
        assert_eq!(Part::query().count().on(cached).await?, before + 3);
        Ok(())
    })
    .await
}

/// Bulk upsert on the pool: one statement without `BEGIN`, chunked ones in a transaction.
async fn upsert_runs_on_the_pool(db: &Db, log: &Log) -> Result<()> {
    take(log);
    let n = Part::upsert_all([
        Part::new().set(Part::code, "u1").set(Part::hits, 1),
        Part::new().set(Part::code, "u2").set(Part::hits, 1),
    ])
    .on_conflict(Part::code)
    .update_all_columns()
    .run()
    .on(db)
    .await?;
    assert_eq!(n, 2);
    let seen = take(log);
    assert_eq!((writes(&seen), controls(&seen).len()), (1, 0), "{seen:?}");

    let rows = Part::upsert_all([
        Part::new()
            .set(Part::code, "u1")
            .set(Part::hits, 5)
            .set(Part::note, "n"),
        row("u3").set(Part::note, "n"),
    ])
    .on_conflict(Part::code)
    .update_all_columns()
    .returning()
    .on(db)
    .await?;
    assert_eq!(rows.len(), 2);
    let seen = take(log);
    // Rows of one shape are one statement (D1838); the chunked run is `chunks_at_the_bind_limit`.
    assert_eq!((writes(&seen), controls(&seen).len()), (1, 0), "{seen:?}");
    assert_eq!(
        Part::filter(Part::code.eq("u1")).sole().on(db).await?.hits,
        5
    );
    Ok(())
}

/// One `set` takes a value, an expression or NULL.
async fn upsert_set_takes_null(db: &Db) -> Result<()> {
    Part::new()
        .set(Part::code, "n1")
        .set(Part::note, "old")
        .set(Part::hits, 1)
        .create()
        .on(db)
        .await?;
    let upsert = || {
        Part::upsert(Part::new().set(Part::code, "n1").set(Part::hits, 10)).on_conflict(Part::code)
    };
    upsert()
        .set(Part::note, None::<String>)
        .run()
        .on(db)
        .await?;
    let part = Part::filter(Part::code.eq("n1")).sole().on(db).await?;
    assert_eq!((part.note.as_deref(), part.hits), (None, 1));
    upsert()
        .set(Part::note, Some("fresh".to_owned()))
        .set(Part::hits, Part::hits + 1)
        .run()
        .on(db)
        .await?;
    let part = Part::filter(Part::code.eq("n1")).sole().on(db).await?;
    assert_eq!((part.note.as_deref(), part.hits), (Some("fresh"), 2));
    Ok(())
}

/// `update_all_columns` writes what `update_all` wrote: every column the row sets but the
/// target, the key and `created_at`.
async fn update_all_columns_sql(db: &Db, log: &Log) -> Result<()> {
    take(log);
    Part::upsert(
        Part::new()
            .set(Part::code, "s1")
            .set(Part::hits, 3)
            .set(Part::note, "z"),
    )
    .on_conflict(Part::code)
    .update_all_columns()
    .run()
    .on(db)
    .await?;
    let seen = take(log);
    let sql = &seen
        .iter()
        .find(|(s, _)| s.starts_with("INSERT"))
        .expect("an insert")
        .0;
    let (_, update) = sql.split_once("DO UPDATE SET").expect("DO UPDATE");
    for column in ["note", "hits"] {
        assert!(
            update.contains(&format!(r#""{column}" = "excluded"."{column}""#)),
            "{sql}"
        );
    }
    assert!(
        !update.contains(r#""created_at" ="#) && !update.contains(r#""code" = "excluded""#),
        "{sql}"
    );
    let expected = if db.dialect() == Dialect::Sqlite {
        SQLITE_UPSERT
    } else {
        POSTGRES_UPSERT
    };
    assert_eq!(sql, expected);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log = record(db);
    insert_many_runs_on_the_pool(db, &log).await?;
    chunks_at_the_bind_limit(db, &log).await?;
    failed_chunks_roll_back(db).await?;
    cached_pool_runs_bulk_writes(db).await?;
    guide_67(db).await?;
    insert_many_of_records_keeps_keys_and_timestamps(db).await?;
    upsert_runs_on_the_pool(db, &log).await?;
    upsert_set_takes_null(db).await?;
    update_all_columns_sql(db, &log).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("b7w_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE b7w_parts").run().on(&db).await?;
    Ok(())
}
