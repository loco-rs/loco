//! The query cache of unit Q2 (D119): `db.cached(..)` / `Cached::new(&db)`.
//! SQL snapshots of the statement stream for SQLite and Postgres; the behaviour runs
//! against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §55 is `guide_cache_block`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{CacheStats, Cached};

#[model(table_name = "q2_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE q2_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)"];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS q2_notes",
    "CREATE TABLE q2_notes (id bigserial PRIMARY KEY, title text NOT NULL)",
];

/// Every statement the pool ran, in order (the hook sees only what reached the database).
fn recorder(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&log);
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    log
}

fn sent(log: &Arc<Mutex<Vec<String>>>) -> usize {
    log.lock().unwrap().len()
}

const fn stats(hits: u64, misses: u64, clears: u64, size: usize) -> CacheStats {
    CacheStats {
        hits,
        misses,
        clears,
        size,
    }
}

/// `Note.cache { Note.find(1); Note.find(1) }` sends one statement.
async fn guide_cache_block(db: &Db) -> Result<()> {
    db.cached(async |db| {
        let first = Note::query()
            .filter(Note::title.eq("a"))
            .all()
            .on(db)
            .await?;
        let again = Note::query()
            .filter(Note::title.eq("a"))
            .all()
            .on(db)
            .await?;
        assert_eq!(first.len(), again.len());
        assert_eq!(db.stats(), stats(1, 1, 0, 1));
        Ok::<_, Error>(())
    })
    .await
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Note::new().set(Note::title, "a").create().on(db).await?;
    Note::new().set(Note::title, "b").create().on(db).await?;
    guide_cache_block(db).await?;
    let log = recorder(db);
    let by = |t: &'static str| Note::query().filter(Note::title.eq(t));

    // Hits send nothing; another bind is another statement.
    let cache = Cached::new(db);
    by("a").all().on(&cache).await?;
    by("a").all().on(&cache).await?;
    by("b").all().on(&cache).await?;
    assert_eq!(sent(&log), 2);
    assert_eq!(cache.stats(), stats(1, 2, 0, 2));

    // A write through the cache empties it; the next read goes to the database.
    Note::new()
        .set(Note::title, "c")
        .create()
        .on(&cache)
        .await?;
    assert_eq!(cache.stats().clears, 1);
    assert!(cache.is_empty());
    by("a").all().on(&cache).await?;
    assert_eq!(cache.stats().misses, 3);

    // A write that does not go through it is not seen: the stale answer is the Rails one
    // for another connection, and `clear` is the remedy.
    assert_eq!(Note::query().count().on(&cache).await?, 3);
    Note::new().set(Note::title, "d").create().on(db).await?;
    assert_eq!(Note::query().count().on(&cache).await?, 3);
    cache.clear();
    assert_eq!(Note::query().count().on(&cache).await?, 4);

    // `uncached`: reads are not remembered, but a write inside still empties the cache.
    let before = cache.stats();
    cache
        .uncached(async |db| {
            Note::query().count().on(db).await?;
            Note::query().count().on(db).await?;
            assert_eq!(db.stats().hits, before.hits);
            assert_eq!(db.stats().size, before.size);
            Note::new().set(Note::title, "e").create().on(db).await?;
            assert!(db.is_empty());
            Ok::<_, Error>(())
        })
        .await?;
    // ... unless it said it will not (`uncached(dirties: false)`).
    Note::query().count().on(&cache).await?;
    assert_eq!(cache.len(), 1);
    cache
        .uncached_clean(async |db| {
            Note::new()
                .set(Note::title, "f")
                .create()
                .on(db)
                .await
                .map(|_| ())
        })
        .await?;
    assert_eq!(cache.len(), 1);
    // A nested `cached` inside an uncached block turns caching back on.
    cache
        .uncached_clean(async |db| {
            db.cached(async |db| {
                Note::new()
                    .set(Note::title, "g")
                    .create()
                    .on(db)
                    .await
                    .map(|_| ())
            })
            .await
        })
        .await?;
    assert!(cache.is_empty());

    // A transaction block that fails is rolled back and takes the cache with it.
    Note::query().count().on(&cache).await?;
    let rolled = cache
        .transaction(async |tx| {
            Note::new().set(Note::title, "h").create().on(tx).await?;
            Note::query().count().on(tx).await?;
            Err::<(), _>(Error::Configuration("roll back".to_owned()))
        })
        .await;
    assert!(rolled.is_err());
    assert!(cache.is_empty());
    let n = Note::query().count().on(&cache).await?;
    assert_eq!(n, Note::query().count().on(db).await?);

    // Least recently used goes first.
    let small = Cached::with_capacity(db, 2);
    by("a").all().on(&small).await?;
    by("b").all().on(&small).await?;
    by("a").all().on(&small).await?; // touch `a`
    by("c").all().on(&small).await?; // evicts `b`
    let seen = sent(&log);
    by("a").all().on(&small).await?;
    assert_eq!(sent(&log), seen);
    by("b").all().on(&small).await?;
    assert_eq!(sent(&log), seen + 1);
    assert_eq!(small.len(), 2);

    // The cache can sit over a transaction too, and a hit still sends nothing.
    db.transaction(async |tx| {
        tx.cached(async |c| {
            let a = by("a").all().on(c).await?;
            let b = by("a").all().on(c).await?;
            assert_eq!(a.len(), b.len());
            assert_eq!(c.stats().hits, 1);
            Ok::<_, Error>(())
        })
        .await
    })
    .await?;
    Ok(())
}

/// The statements a cached block sends, per dialect.
async fn stream(db: &Db, ddl: &[&str]) -> Result<Vec<String>> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log = recorder(db);
    let cache = Cached::new(db);
    let a = || Note::query().filter(Note::title.eq("a")).count().on(&cache);
    a().await?;
    a().await?;
    Note::new()
        .set(Note::title, "a")
        .create()
        .on(&cache)
        .await?;
    a().await?;
    let out = log.lock().unwrap().clone();
    Ok(out)
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let sqls = stream(&db, &SQLITE_DDL).await?;
    // One count (the repeat is a hit), the insert, the count again.
    assert_eq!(
        sqls,
        [
            r#"SELECT COUNT(*) FROM "q2_notes" WHERE "q2_notes"."title" = ?"#,
            r#"INSERT INTO "q2_notes" ("title") VALUES (?) RETURNING "id", "title""#,
            r#"SELECT COUNT(*) FROM "q2_notes" WHERE "q2_notes"."title" = ?"#,
        ]
    );
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("q2_query_cache: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let sqls = stream(&db, &POSTGRES_DDL).await?;
    assert_eq!(
        sqls,
        [
            r#"SELECT COUNT(*) FROM "q2_notes" WHERE "q2_notes"."title" = $1"#,
            r#"INSERT INTO "q2_notes" ("title") VALUES ($1) RETURNING "id", "title""#,
            r#"SELECT COUNT(*) FROM "q2_notes" WHERE "q2_notes"."title" = $1"#,
        ]
    );
    every_check(&db, &POSTGRES_DDL).await?;
    // A locking read is neither answered from the cache nor remembered.
    let cache = Cached::new(&db);
    Note::query().lock().all().on(&cache).await?;
    Note::query().lock().all().on(&cache).await?;
    assert_eq!(cache.stats(), stats(0, 0, 0, 0));
    raw::execute("DROP TABLE q2_notes").run().on(&db).await?;
    Ok(())
}
