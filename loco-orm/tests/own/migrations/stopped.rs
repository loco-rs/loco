//! A migration outside a transaction that stopped half way: what is left to do, by hand or not.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::StoppedMigration;
use loco_orm::Db;

use super::common::{dbs, pg_database, NoTx};
use super::{number, run, up};

/// Runs `change` outside a transaction, sees it fail, and asks what was done.
async fn stopped(db: &Db, version: i64, change: fn(&mut Schema)) -> StoppedMigration {
    let one = Migrations::new().add(version, "half", NoTx(change));
    let migrator = Migrator::new(db, one);
    migrator.up().await.unwrap_err();
    migrator.stopped(Direction::Up).await.unwrap().unwrap()
}

#[tokio::test]
async fn the_steps_done_and_those_left_are_listed() {
    for db in dbs("own_mg_stopped").await {
        let whole = Migrations::new().add(1, "whole", NoTx(|s| s.execute("SELECT 1")));
        let migrator = Migrator::new(&db, whole);
        migrator.up().await.unwrap();
        assert_eq!(migrator.stopped(Direction::Up).await.unwrap(), None);

        let half = stopped(&db, 2, |s| {
            s.create_table("books", |t| {
                t.id();
            });
            s.add_column("books", "title", |c| {
                c.string().null();
            });
            s.add_index("nowhere", "title");
            s.create_table("shops", |t| {
                t.id();
            });
        })
        .await;
        assert_eq!((half.version, half.name.as_str()), (2, "half"));
        assert_eq!(
            half.completed,
            ["create_table books", "add_column books.title"]
        );
        assert_eq!(half.remaining.len(), 2, "{half:?}");
        assert_eq!(half.remaining[1], "create_table shops");
        assert!(!half.nothing_ran);
        assert!(half.invalid_indexes.is_empty());

        // Without the migration in the code, only its name is known.
        let other = Migrator::new(&db, Migrations::new());
        let unknown = other.stopped(Direction::Up).await.unwrap().unwrap();
        assert_eq!((unknown.version, unknown.name.as_str()), (2, "half"));
        assert!(unknown.completed.is_empty() && unknown.remaining.is_empty());
    }
}

/// A first step of one statement that failed did nothing; one of several may have done a part.
#[tokio::test]
async fn a_first_step_that_failed_may_have_done_nothing() {
    for db in dbs("own_mg_nothing").await {
        let one = stopped(&db, 1, |s| s.execute("INSERT INTO nowhere VALUES (1)"));
        assert!(one.await.nothing_ran, "{:?}", db.dialect());
    }
    for db in dbs("own_mg_a_part").await {
        run(&db, "CREATE TABLE books (id integer)").await;
        run(&db, "CREATE INDEX taken ON books (id)").await;
        let two = stopped(&db, 1, |s| {
            s.create_table("shops", |t| {
                t.integer("rank");
                t.index("rank").name("taken");
            });
        });
        assert!(!two.await.nothing_ran, "{:?}", db.dialect());
        assert_eq!(number(&db, "SELECT count(*) FROM shops").await, 0);
    }
    for db in dbs("own_mg_second").await {
        let second = stopped(&db, 1, |s| {
            s.execute("SELECT 1");
            s.execute("INSERT INTO nowhere VALUES (1)");
        });
        let second = second.await;
        assert!(!second.nothing_ran, "{:?}", db.dialect());
        assert_eq!((second.completed.len(), second.remaining.len()), (1, 1));
    }
}

/// `CREATE INDEX CONCURRENTLY` that fails leaves an index PostgreSQL maintains and never reads.
#[tokio::test]
async fn an_invalid_index_is_found_and_dropped() {
    const INVALID: &str =
        "SELECT count(*) FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid \
         WHERE c.relname = 'one_title' AND NOT i.indisvalid \
         AND c.relnamespace = current_schema()::regnamespace";
    const ANY: &str = "SELECT count(*) FROM pg_class WHERE relname = 'one_title' \
         AND relnamespace = current_schema()::regnamespace";
    // `CONCURRENTLY` waits for every transaction of its database, those of other tests too.
    let Some((db, _)) = pg_database("mg_invalid").await else {
        return;
    };
    run(&db, "CREATE TABLE books (title text)").await;
    run(&db, "INSERT INTO books VALUES ('a'), ('a')").await;
    let half = stopped(&db, 1, |s| {
        s.add_index("books", "title")
            .unique()
            .name("one_title")
            .comment("no two alike")
            .concurrently();
    })
    .await;
    assert_eq!(number(&db, INVALID).await, 1);
    assert_eq!(half.invalid_indexes, ["one_title"]);
    assert!(half.nothing_ran);

    let migrator = Migrator::new(&db, Migrations::new());
    // An index that was repaired since is left alone.
    run(&db, "DELETE FROM books").await;
    run(&db, "REINDEX INDEX one_title").await;
    migrator.drop_invalid_indexes(&half).await.unwrap();
    assert_eq!(number(&db, ANY).await, 1);

    run(&db, "DROP INDEX one_title").await;
    migrator.drop_invalid_indexes(&half).await.unwrap();
    run(&db, "INSERT INTO books VALUES ('a'), ('a')").await;
    let failed = "CREATE UNIQUE INDEX CONCURRENTLY one_title ON books (title)";
    loco_orm::raw::execute(failed)
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert_eq!(number(&db, INVALID).await, 1);
    migrator.drop_invalid_indexes(&half).await.unwrap();
    assert_eq!(number(&db, ANY).await, 0);
}

/// The index was built and what came after it failed: something ran.
#[tokio::test]
async fn a_built_index_is_not_nothing() {
    // `CONCURRENTLY` waits for every transaction of its database, those of other tests too.
    let Some((db, _)) = pg_database("mg_built").await else {
        return;
    };
    run(&db, "CREATE TABLE books (title text)").await;
    let built = stopped(&db, 1, |s| {
        s.change_table("books", |t| {
            t.index("title").name("by_title").concurrently();
        });
        s.execute("INSERT INTO nowhere VALUES (1)");
    })
    .await;
    assert_eq!(built.completed.len(), 1);
    assert!(built.invalid_indexes.is_empty() && !built.nothing_ran);
}

/// Neither way does a stopped migration let the next one run.
#[tokio::test]
async fn nothing_runs_after_a_stopped_migration() {
    for db in dbs("own_mg_after").await {
        stopped(&db, 4, |s| {
            s.execute("CREATE TABLE half (id integer)");
            s.execute("INSERT INTO nowhere VALUES (1)");
        })
        .await;
        let next = up(&db, 5, |s| s.execute("SELECT 1")).await.unwrap_err();
        assert!(
            matches!(
                next,
                loco_orm::Error::MigrationDirty {
                    version: 4,
                    completed_operations: 1
                }
            ),
            "{next:?}"
        );
    }
}
