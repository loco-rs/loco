//! D1407: data steps in migrations, `Schema::run` and `Schema::run_with_down`. Both dialects.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::common;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::raw;
use loco_orm::{Db, Error};

struct Base;
impl Change for Base {
    fn change(&self, s: &mut Schema) {
        s.create_table("st_dm", |t| {
            t.id();
            t.string("name");
        });
        s.run_with_down(
            |db| {
                Box::pin(async move {
                    for n in ["a", "b", "c"] {
                        raw::execute("INSERT INTO st_dm (name) VALUES (?)")
                            .portable()
                            .bind(n)
                            .run()
                            .on(db)
                            .await?;
                    }
                    Ok(())
                })
            },
            |db| {
                Box::pin(async move {
                    raw::execute("DELETE FROM st_dm").run().on(db).await?;
                    Ok(())
                })
            },
        );
    }
}

/// Adds a column, backfills it from the data, and has no down for the backfill.
struct Backfill;
impl Change for Backfill {
    fn change(&self, s: &mut Schema) {
        s.add_column("st_dm", "upper", |c| {
            c.string().null();
        });
        s.run(|db| {
            Box::pin(async move {
                raw::execute("UPDATE st_dm SET upper = UPPER(name)")
                    .run()
                    .on(db)
                    .await?;
                Ok(())
            })
        });
    }
}

/// A data step that fails after writing: the whole migration must roll back.
struct Fails;
impl Change for Fails {
    fn change(&self, s: &mut Schema) {
        s.add_column("st_dm", "x", |c| {
            c.integer().null();
        });
        s.run(|db| {
            Box::pin(async move {
                raw::execute("UPDATE st_dm SET x = 1").run().on(db).await?;
                raw::execute("INSERT INTO st_no_such (a) VALUES (1)")
                    .run()
                    .on(db)
                    .await?;
                Ok(())
            })
        });
    }
}

/// A backfill inside `up_only`, and one in a non-transactional migration.
struct UpOnly;
impl Change for UpOnly {
    fn change(&self, s: &mut Schema) {
        s.add_column("st_dm", "tag", |c| {
            c.string().null();
        });
        s.up_only(|s| {
            s.run(|db| {
                Box::pin(async move {
                    raw::execute("UPDATE st_dm SET tag = 't'")
                        .run()
                        .on(db)
                        .await?;
                    Ok(())
                })
            });
        });
    }
    fn transactional(&self) -> bool {
        false
    }
}

async fn names(db: &Db) -> Vec<String> {
    raw::query::<(String,)>("SELECT name FROM st_dm ORDER BY name")
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.0)
        .collect()
}

async fn up_and_down(db: Db) {
    let m = Migrations::new().add(1, "base", Base);
    let migrator = Migrator::new(&db, m);
    migrator.up().await.unwrap();
    assert_eq!(names(&db).await, ["a", "b", "c"]);
    migrator.down(1).await.unwrap();
    // The down step ran before the table went away; the table is gone.
    assert!(raw::query::<(i64,)>("SELECT COUNT(*) FROM st_dm")
        .all()
        .on(&db)
        .await
        .is_err());
    migrator.up().await.unwrap();
    assert_eq!(names(&db).await, ["a", "b", "c"]);
}

async fn run_without_down_refuses_rollback(db: Db) {
    let m = Migrations::new()
        .add(1, "base", Base)
        .add(2, "bf", Backfill);
    let migrator = Migrator::new(&db, m);
    migrator.up().await.unwrap();
    let rows: Vec<(String,)> = raw::query("SELECT upper FROM st_dm ORDER BY upper")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        rows.into_iter().map(|r| r.0).collect::<Vec<_>>(),
        ["A", "B", "C"]
    );
    let err = migrator.down(1).await.unwrap_err();
    assert!(
        matches!(err, Error::Irreversible { version: 2, .. }),
        "{err}"
    );
    // Refused before anything ran: the column and the ledger row are intact.
    let rows: Vec<(String,)> = raw::query("SELECT upper FROM st_dm ORDER BY upper")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(migrator.current_version().await.unwrap(), Some(2));
}

async fn failing_step_rolls_back_the_migration(db: Db) {
    let m = Migrations::new()
        .add(1, "base", Base)
        .add(2, "fails", Fails);
    let migrator = Migrator::new(&db, m);
    assert!(migrator.up().await.is_err());
    assert_eq!(migrator.current_version().await.unwrap(), Some(1));
    // The column and the UPDATE are gone with the transaction.
    assert!(raw::query::<(i64,)>("SELECT x FROM st_dm")
        .all()
        .on(&db)
        .await
        .is_err());
}

async fn up_only_and_non_transactional(db: Db) {
    let m = Migrations::new().add(1, "base", Base).add(2, "u", UpOnly);
    let migrator = Migrator::new(&db, m);
    migrator.up().await.unwrap();
    let tags: Vec<(String,)> = raw::query("SELECT tag FROM st_dm")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(tags.len(), 3);
    migrator.down(1).await.unwrap();
    assert_eq!(migrator.current_version().await.unwrap(), Some(1));
}

#[allow(
    clippy::unused_async,
    reason = "callers await it, like the other async test helpers"
)]
async fn plan_shows_the_step(db: Db) {
    let m = Migrations::new()
        .add(1, "base", Base)
        .add(2, "bf", Backfill);
    let migrator = Migrator::new(&db, m);
    let lines = migrator.plan(Direction::Up, db.dialect()).unwrap();
    assert!(lines.iter().any(|l| l.starts_with("-- run ")), "{lines:?}");
    let down = migrator.plan(Direction::Down, db.dialect());
    assert!(down.is_err(), "{down:?}");
}

#[tokio::test]
async fn sqlite_up_and_down() {
    up_and_down(common::sqlite().await).await;
}
#[tokio::test]
async fn sqlite_run_without_down_refuses_rollback() {
    run_without_down_refuses_rollback(common::sqlite().await).await;
}
#[tokio::test]
async fn sqlite_failing_step_rolls_back_the_migration() {
    failing_step_rolls_back_the_migration(common::sqlite().await).await;
}
#[tokio::test]
async fn sqlite_plan_shows_the_step() {
    plan_shows_the_step(common::sqlite().await).await;
}
#[tokio::test]
async fn pg_up_and_down() {
    if let Some(db) = common::pg("st_dm1").await {
        up_and_down(db).await;
    }
}
#[tokio::test]
async fn pg_run_without_down_refuses_rollback() {
    if let Some(db) = common::pg("st_dm2").await {
        run_without_down_refuses_rollback(db).await;
    }
}
#[tokio::test]
async fn pg_failing_step_rolls_back_the_migration() {
    if let Some(db) = common::pg("st_dm3").await {
        failing_step_rolls_back_the_migration(db).await;
    }
}
#[tokio::test]
async fn pg_plan_shows_the_step() {
    if let Some(db) = common::pg("st_dm4").await {
        plan_shows_the_step(db).await;
    }
}
#[tokio::test]
async fn sqlite_up_only_and_non_transactional() {
    up_only_and_non_transactional(common::sqlite().await).await;
}
#[tokio::test]
async fn pg_up_only_and_non_transactional() {
    if let Some(db) = common::pg("st_dm5").await {
        up_only_and_non_transactional(db).await;
    }
}
