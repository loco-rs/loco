//! Several processes that migrate one database at the same time.
use loco_orm::migrate::prelude::*;
use loco_orm::{ConnectOptions, Db, Dialect, Error, JournalMode};

use super::common::{pg, pg_server_url, NoTx, F};
use super::support::File;
use super::text;

/// A table with an index, then changes that SQLite makes by building the table again.
fn all(apart: bool) -> Migrations {
    let mut all = Migrations::new()
        .add(
            1,
            "items",
            F(|s| {
                s.create_table("items", |t| {
                    t.id();
                    t.string("name").null();
                    t.integer("rank").default(0);
                });
            }),
        )
        .add(
            2,
            "notes",
            F(|s| {
                s.create_table("notes", |t| {
                    t.id();
                    t.references("item_id", "items");
                });
            }),
        );
    for at in 0..8 {
        let first = 3 + at * 5;
        all = all
            .add(
                first,
                "index",
                F(|s| {
                    s.add_index("items", ["name"]);
                }),
            )
            .add(
                first + 1,
                "not_null",
                F(|s| {
                    s.change_column_null("items", "name", false);
                }),
            )
            .add(
                first + 2,
                "remove_index",
                F(|s| {
                    s.remove_index("items", ["name"]);
                }),
            )
            .add(
                first + 3,
                "null",
                F(|s| {
                    s.change_column_null("items", "name", true);
                }),
            )
            .add(
                first + 4,
                "widen",
                F(|s| {
                    s.change_column("items", "rank", |c| {
                        c.bigint();
                    });
                }),
            );
    }
    if apart {
        all = all.add(
            50,
            "apart",
            NoTx(|s| s.execute_with_down("CREATE TABLE apart (id integer)", "DROP TABLE apart")),
        );
    }
    all
}

/// The migrations each of four pools made, or its error.
async fn at_once(pools: Vec<Db>, apart: bool) -> Vec<Result<Vec<i64>, Error>> {
    let runs = pools.into_iter().map(|db| {
        tokio::spawn(async move {
            let made = Migrator::new(&db, all(apart))
                .environment("test")
                .up()
                .await?;
            Ok(made.iter().map(|m| m.version).collect())
        })
    });
    let mut out = Vec::new();
    for run in runs.collect::<Vec<_>>() {
        out.push(run.await.unwrap());
    }
    out
}

fn each_once(runs: Vec<Result<Vec<i64>, Error>>, count: usize, what: &str) {
    let mut made = Vec::new();
    for run in runs {
        made.extend(run.unwrap_or_else(|e| panic!("{what}: {e}")));
    }
    made.sort_unstable();
    let sorted = made.clone();
    made.dedup();
    assert_eq!((made.len(), &made), (count, &sorted), "{what}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_run_succeeds_and_each_migration_runs_once() {
    for round in 0..10 {
        for (journal, apart) in [(JournalMode::Wal, false), (JournalMode::Delete, true)] {
            let file = File::new(&format!("together_{round}_{apart}"));
            let mut pools = Vec::new();
            for _ in 0..4 {
                let options = ConnectOptions::new(file.url()).journal_mode(journal);
                pools.push(Db::connect_with(options).await.unwrap());
            }
            let db = pools[0].clone();
            let runs = at_once(pools, apart).await;
            each_once(runs, 42 + usize::from(apart), "sqlite");
            let kept = text(&db, "SELECT value FROM ar_internal_metadata").await;
            assert_eq!(kept.unwrap(), "test");
        }
    }
    let Some(db) = pg("own_mg_together").await else {
        return;
    };
    assert_eq!(db.dialect(), Dialect::Postgres);
    db.close().await;
    let url = pg_server_url().unwrap();
    let url = format!("{url}?options=-c%20search_path%3Down_mg_together");
    let mut pools = Vec::new();
    for _ in 0..4 {
        pools.push(Db::connect(&url).await.unwrap());
    }
    each_once(at_once(pools, true).await, 43, "postgres");
}
