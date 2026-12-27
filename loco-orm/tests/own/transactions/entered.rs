//! A statement belongs to the scope it is awaited in, not to the one it is handed over in.
use std::future::IntoFuture;

use super::*;
use loco_orm::prelude::*;
use loco_orm::{Current, Role};

#[model(table_name = "entered_probes")]
pub struct Probe {
    pub id: Id<Probe>,
}

#[model(table_name = "entered_marks")]
pub struct Mark {
    pub id: Id<Mark>,
    pub name: String,
}

/// Three databases of one kind: the program's, one entered, and one that is walked.
async fn three(name: &str) -> Vec<[Db; 3]> {
    let mut each = Vec::new();
    for part in ["main", "inner", "source"] {
        each.push(targets(&format!("{name}_{part}")).await);
    }
    let mut out = Vec::new();
    let [main, inner, source] = <[_; 3]>::try_from(each).unwrap_or_else(|_| unreachable!());
    for ((main, inner), source) in main.into_iter().zip(inner).zip(source) {
        let mut dbs = Vec::new();
        for options in [main, inner, source] {
            let db = Db::connect_with(options).await.unwrap();
            let key = if db.dialect() == Dialect::Postgres {
                "bigserial PRIMARY KEY"
            } else {
                "INTEGER PRIMARY KEY"
            };
            run(&db, &format!("CREATE TABLE entered_probes (id {key})")).await;
            run(
                &db,
                &format!("CREATE TABLE entered_marks (id {key}, name text NOT NULL)"),
            )
            .await;
            Probe::new().create().on(&db).await.unwrap();
            Probe::new().create().on(&db).await.unwrap();
            dbs.push(db);
        }
        out.push(<[Db; 3]>::try_from(dbs).unwrap_or_else(|_| unreachable!()));
    }
    out
}

async fn mark(name: &str) -> loco_orm::Result<()> {
    Mark::new().set(Mark::name, name).create().await.map(drop)
}

async fn marks(db: &Db) -> i64 {
    Mark::count().on(db).await.unwrap()
}

/// Every walk of `source` as an argument of `inner.scope(..)`: what its callback writes goes to `inner`.
#[tokio::test]
async fn a_callback_writes_to_the_scope_its_statement_is_awaited_in() {
    for [main, inner, source] in three("entered_walk").await {
        let src = &source;
        main.scope(async {
            inner
                .scope(
                    Probe::query()
                        .find_each(async |_| mark("each").await)
                        .on(src),
                )
                .await
                .unwrap();
            inner
                .scope(
                    Probe::query()
                        .find_in_batches(async |_| mark("batch").await)
                        .on(src),
                )
                .await
                .unwrap();
            inner
                .scope(
                    Probe::query()
                        .in_batches()
                        .each(|_| async { mark("in").await })
                        .on(src),
                )
                .await
                .unwrap();
            inner
                .scope(
                    Probe::query()
                        .in_batches()
                        .each_record(|_| async { mark("record").await })
                        .on(src),
                )
                .await
                .unwrap();
        })
        .await;
        let counts = [
            marks(&main).await,
            marks(&inner).await,
            marks(&source).await,
        ];
        assert_eq!(counts, [0, 6, 0], "{:?}", main.dialect());
    }
}

/// The same through a transaction, a savepoint, a role and a cache.
#[tokio::test]
async fn every_block_is_entered_before_its_statement_is() {
    for [main, inner, source] in three("entered_block").await {
        let src = &source;
        let walk = || {
            Probe::query()
                .find_each(async |_| mark("one").await)
                .on(src)
                .into_future()
        };
        main.scope(async {
            inner
                .transaction(|_tx: &Transaction<'_>| walk())
                .await
                .unwrap();
            inner
                .transaction_with(loco_orm::TxOptions::new(), |_tx: &Transaction<'_>| walk())
                .await
                .unwrap();
            let tx = inner.begin().await.unwrap();
            tx.scope(walk()).await.unwrap();
            let point = tx.begin_savepoint().await.unwrap();
            point.scope(walk()).await.unwrap();
            point.release().await.unwrap();
            tx.commit().await.unwrap();
            // Built before anything is entered, awaited in the block.
            let built = walk();
            inner.scope(async { built.await }).await.unwrap();
        })
        .await;
        let counts = [
            marks(&main).await,
            marks(&inner).await,
            marks(&source).await,
        ];
        assert_eq!(counts, [0, 10, 0], "{:?}", main.dialect());
    }
}

/// `.on(&db)` joins the transaction that is open on `db` where the statement is awaited.
#[tokio::test]
async fn a_write_on_the_database_of_a_block_is_in_the_block() {
    for [main, inner, _] in three("entered_join").await {
        let write = |db: &Db| Mark::new().set(Mark::name, "w").create().on(db);
        main.scope(async {
            let tx = inner.begin().await.unwrap();
            tx.scope(write(&inner)).await.unwrap();
            tx.scope(inner.scope(write(&inner))).await.unwrap();
            tx.rollback().await.unwrap();
            assert_eq!(marks(&inner).await, 0);

            let undone = inner
                .transaction(|_tx: &Transaction<'_>| {
                    let write = write(&inner).into_future();
                    async move {
                        write.await?;
                        Err::<(), _>(loco_orm::Error::Configuration("undone".to_owned()))
                    }
                })
                .await;
            assert!(undone.is_err());
            assert_eq!(marks(&inner).await, 0, "{:?}", inner.dialect());
        })
        .await;
    }
}

/// What a callback asks before its first await is answered in the scope too.
#[tokio::test]
async fn a_closure_runs_in_the_scope_of_its_future() {
    for [main, inner, source] in three("entered_sync").await {
        let id = |db: &Db| db.pool_id(Role::Writing);
        let here = || Current::db().map(|db| id(&db));
        main.scope(async {
            let in_block = inner
                .transaction(|_tx: &Transaction<'_>| {
                    let db = here();
                    async move { Ok::<_, loco_orm::Error>(db) }
                })
                .await
                .unwrap();
            assert_eq!(in_block, Some(id(&inner)));
            let mut seen = Vec::new();
            Probe::query()
                .in_batches()
                .each_record(|_| {
                    seen.push(here());
                    async { Ok(()) }
                })
                .on(&source)
                .await
                .unwrap();
            assert_eq!(seen, [Some(id(&main)); 2]);
        })
        .await;
    }
}
