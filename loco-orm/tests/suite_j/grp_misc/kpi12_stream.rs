//! `stream.interleaved`: another operation is issued while a row iteration is
//! open. The batch iterators (`find_each`, `find_in_batches`, `in_batches`) are the only
//! row-at-a-time reads, and each hands over a batch it already holds, so an inner operation on
//! the same executor, or on the pool, must work; with a pool of one connection and a
//! transaction holding it, the pool handle joins that transaction (Rails) instead of waiting.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};
use std::time::Duration;

#[model(table_name = "ks_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub owner: String,
    pub qty: i32,
}

async fn dbs(name: &str, max: u32) -> scratch::Held<Vec<(&'static str, Db)>> {
    let opt = |o: ConnectOptions| {
        o.max_connections(max)
            .acquire_timeout(Duration::from_millis(300))
    };
    let mut out = Vec::new();
    let file = scratch::path(format!("kpi12s_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let db = Db::connect_with(opt(ConnectOptions::new(format!(
        "sqlite://{}?mode=rwc",
        file.display()
    ))))
    .await
    .unwrap();
    raw::execute("CREATE TABLE ks_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, owner TEXT NOT NULL, qty INTEGER NOT NULL)")
        .run().on(&db).await.unwrap();
    out.push(("sqlite", db));
    if let Ok(url) = crate::common::pg_server_url() {
        let admin = Db::connect(&url).await.unwrap();
        let schema = format!("ks_{name}");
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
        let db = Db::connect_with(opt(ConnectOptions::new(&url)
            .session_variable("search_path", loco_orm::SessionValue::Text(schema))))
        .await
        .unwrap();
        raw::execute("CREATE TABLE ks_notes (id bigserial PRIMARY KEY, owner text NOT NULL, qty integer NOT NULL)")
            .run().on(&db).await.unwrap();
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [file])
}

async fn seed(ex: &impl Writes<Note>, owner: &str) {
    for q in 1..=5 {
        Note::new()
            .set(Note::owner, owner)
            .set(Note::qty, q)
            .create()
            .on(ex)
            .await
            .unwrap();
    }
}

/// While `find_each` iterates `outer`, run one inner operation per class on `inner`.
async fn interleave(
    outer: &impl Writes<Note>,
    inner: &impl Writes<Note>,
    owner: &str,
    writes: bool,
) -> Result<()> {
    let mine = || Note::filter(Note::owner.eq(owner));
    let seen = std::cell::Cell::new(0u64);
    mine()
        .batch_size(2)
        .find_each(async |row: Note| {
            // find.by_key, find.all, agg.count, write.update, conn.raw_query on the inner executor
            assert_eq!(Note::find(row.id).on(inner).await?.qty, row.qty);
            assert_eq!(mine().all().on(inner).await?.len(), 5);
            assert_eq!(mine().count().on(inner).await?, 5);
            if writes {
                mine()
                    .filter(Note::id.eq(row.id))
                    .change()
                    .set(Note::qty, row.qty)
                    .update_all()
                    .on(inner)
                    .await?;
            }
            let (one,) = raw::query::<(i64,)>("SELECT 1")
                .first()
                .on(inner)
                .await?
                .unwrap();
            assert_eq!(one, 1);
            seen.set(seen.get() + 1);
            Ok(())
        })
        .on(outer)
        .await?;
    assert_eq!(seen.get(), 5);
    // in_batches over the open iteration, with a create and a delete in the middle
    let batches = mine()
        .batch_size(3)
        .find_in_batches(async |_b: Vec<Note>| {
            if writes {
                let extra = Note::new()
                    .set(Note::owner, owner)
                    .set(Note::qty, 99)
                    .create()
                    .on(inner)
                    .await?;
                extra.destroy().on(inner).await?;
            }
            Ok(())
        })
        .on(outer)
        .await?;
    assert_eq!(batches, 2);
    assert_eq!(mine().count().on(outer).await?, 5);
    Ok(())
}

#[tokio::test]
async fn stream_interleaved_same_executor() {
    for (d, db) in dbs("same", 4).await {
        seed(&db, d).await;
        Box::pin(interleave(&db, &db, d, true)).await.unwrap();
        // inside a transaction the inner operation uses the transaction
        db.transaction(async |tx| -> Result<()> { Box::pin(interleave(tx, tx, d, true)).await })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn stream_interleaved_pool() {
    for (d, db) in dbs("pool", 4).await {
        seed(&db, d).await;
        // the outer iteration is on a transaction, the inner operation on the pool
        db.transaction(async |tx| -> Result<()> {
            Box::pin(interleave(tx, &db, d, d == "postgres")).await
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn stream_interleaved_pool_size_1() {
    for (d, db) in dbs("one", 1).await {
        seed(&db, d).await;
        // iteration and inner operation on the pool: nothing is held between batches
        Box::pin(interleave(&db, &db, d, true)).await.unwrap();
        // a transaction holds the only connection: the pool handle inside it joins the
        // transaction (Rails), so nothing waits on a second connection
        db.transaction(async |tx| -> Result<()> { Box::pin(interleave(tx, &db, d, false)).await })
            .await
            .unwrap();
    }
}

// -- `stream(db)`: one statement, rows read from a cursor as they are asked for --------

/// Walk `mine().stream(outer)`, running one inner operation per class on `inner` for each row.
async fn interleave_cursor(
    outer: &impl Writes<Note>,
    inner: &impl Writes<Note>,
    owner: &str,
    writes: bool,
) -> Result<()> {
    let mine = || Note::filter(Note::owner.eq(owner)).order(Note::qty);
    let mut rows = mine().stream().on(outer).await?;
    let mut seen = Vec::new();
    while let Some(row) = rows.next().await? {
        assert_eq!(Note::find(row.id).on(inner).await?.qty, row.qty);
        assert_eq!(mine().all().on(inner).await?.len(), 5);
        assert_eq!(mine().count().on(inner).await?, 5);
        if writes {
            let extra = Note::new()
                .set(Note::owner, "other")
                .set(Note::qty, 0)
                .create()
                .on(inner)
                .await?;
            extra.destroy().on(inner).await?;
        }
        let (one,) = raw::query::<(i64,)>("SELECT 1")
            .first()
            .on(inner)
            .await?
            .unwrap();
        assert_eq!(one, 1);
        seen.push(row.qty);
    }
    assert_eq!(seen, [1, 2, 3, 4, 5]);
    // `each` drains the rest
    let mut left = 0;
    let n = mine()
        .stream()
        .on(outer)
        .await?
        .each(|_row| {
            left += 1;
            async { Ok(()) }
        })
        .await?;
    assert_eq!((n, left), (5, 5));
    Ok(())
}

#[tokio::test]
async fn stream_cursor_pool() {
    for (d, db) in dbs("cpool", 4).await {
        seed(&db, d).await;
        interleave_cursor(&db, &db, d, d == "postgres")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn stream_cursor_tx() {
    for (d, db) in dbs("ctx", 4).await {
        seed(&db, d).await;
        // one connection: the rows are read first, so inner writes on the transaction work
        db.transaction(async |tx| -> Result<()> { interleave_cursor(tx, tx, d, true).await })
            .await
            .unwrap();
        // the outer cursor on a transaction, the inner operation on the pool
        db.transaction(async |tx| -> Result<()> {
            interleave_cursor(tx, &db, d, d == "postgres").await
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn stream_cursor_pool_size_1() {
    for (d, db) in dbs("cone", 1).await {
        seed(&db, d).await;
        // more rows than the cursor reads ahead, so the open cursor really holds the connection
        for q in 6..=60 {
            Note::new()
                .set(Note::owner, d)
                .set(Note::qty, q)
                .create()
                .on(&db)
                .await
                .unwrap();
        }
        let mine = || Note::filter(Note::owner.eq(d)).order(Note::qty);
        // the open cursor holds the only connection: another pool call fails typed
        let mut rows = mine().stream().on(&db).await.unwrap();
        let first = rows.next().await.unwrap().unwrap();
        let err = Note::find(first.id).on(&db).await.unwrap_err();
        assert!(matches!(err, Error::PoolTimeout { .. }), "{d}: {err:?}");
        // dropping it half read gives the connection back
        drop(rows);
        assert_eq!(mine().count().on(&db).await.unwrap(), 60);
        // a drained cursor does too
        let n = mine()
            .stream()
            .on(&db)
            .await
            .unwrap()
            .each(async |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(n, 60);
        assert_eq!(mine().count().on(&db).await.unwrap(), 60);
        // a second cursor while one is open: PoolTimeout at the call, not a hang
        let open = mine().stream().on(&db).await.unwrap();
        let second = mine().stream().on(&db).await;
        assert!(matches!(second, Err(Error::PoolTimeout { .. })), "{d}");
        drop(open);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn stream_cursor_current_thread() {
    for (d, db) in dbs("cct", 4).await {
        seed(&db, d).await;
        interleave_cursor(&db, &db, d, false).await.unwrap();
    }
}
