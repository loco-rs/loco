//! Steps that run Rust, and what a migration says while it runs.
use loco_orm::migrate::prelude::*;
use loco_orm::raw;

use super::common::{dbs, sqlite, F};
use super::{number, up};

/// The lines a verbose run prints, both ways, without the banners and with the times cut off.
async fn says(change: fn(&mut Schema)) -> [Vec<String>; 2] {
    let db = sqlite().await;
    let one = Migrations::new().add(1, "one", F(change));
    let migrator = Migrator::new(&db, one).verbose(true);
    let lines = || {
        let all = migrator.take_messages();
        let said = all
            .into_iter()
            .filter(|l| !l.is_empty() && !l.starts_with("=="));
        said.map(|l| match l.strip_suffix('s') {
            Some(time) if l.starts_with("   -> 0.") => {
                assert_eq!(time.len(), "   -> 0.0000".len(), "{l}");
                "   -> (time)".to_owned()
            }
            _ => l,
        })
        .collect()
    };
    migrator.up().await.unwrap();
    let up = lines();
    migrator.down(1).await.unwrap();
    [up, lines()]
}

/// `say`, its `subitem`, and `say_with_time`, which times what is inside it. Backwards the lines come
/// in the opposite order, and the time still comes last.
#[tokio::test]
async fn a_migration_says_what_it_does() {
    let [up, down] = says(|s| {
        s.say("first");
        s.say_subitem("part");
        s.say_with_time("counting", |s| s.say("inside"));
    })
    .await;
    let counted = ["-- counting", "-- inside", "   -> (time)"];
    assert_eq!(up[..2], ["-- first", "   -> part"]);
    assert_eq!(up[2..], counted);
    assert_eq!(down[..3], counted);
    assert_eq!(down[3..], ["   -> part", "-- first"]);
}

/// Nothing inside `suppress_messages` is printed; what comes before and after is.
#[tokio::test]
async fn messages_can_be_suppressed() {
    let [up, down] = says(|s| {
        s.say("before");
        s.suppress_messages(|s| {
            s.say("hidden");
            s.say_with_time("hidden too", |_| {});
        });
        s.say("after");
    })
    .await;
    assert_eq!(up, ["-- before", "-- after"]);
    assert_eq!(down, ["-- after", "-- before"]);
}

/// What such a block does is done.
#[tokio::test]
async fn a_suppressed_block_still_runs() {
    let db = sqlite().await;
    up(&db, 1, |s| {
        s.suppress_messages(|s| {
            s.create_table("counts", |t| {
                t.integer("n");
            });
        });
    })
    .await
    .unwrap();
    raw::execute("INSERT INTO counts VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
}

fn insert(db: &loco_orm::Connection, n: i64) -> loco_orm::migrate::DataFuture<'_> {
    Box::pin(async move {
        let sql = format!("INSERT INTO counts (n) VALUES ({n})");
        raw::execute(&sql).run().on(db).await.map(|_| ())
    })
}

/// Rust between two statements runs between them, on the migration's connection.
#[tokio::test]
async fn a_step_in_rust_runs_in_its_place() {
    fn change(s: &mut Schema) {
        s.create_table("counts", |t| {
            t.integer("n");
        });
        s.run_with_down(|db| insert(db, 1), |db| insert(db, 100));
        s.execute_with_down(
            "UPDATE counts SET n = n + 10",
            "UPDATE counts SET n = n + 1000",
        );
        s.run_with_down(|db| insert(db, 2), |db| insert(db, 200));
    }
    for db in dbs("own_mg_rust").await {
        let one = || Migrations::new().add(1, "one", F(change));
        Migrator::new(&db, one()).up().await.unwrap();
        // 1 was there for the update, 2 came after it.
        assert_eq!(number(&db, "SELECT sum(n) FROM counts").await, 13);

        let kept = Migrations::new().add(
            2,
            "kept",
            super::common::UpDown(
                |_| {},
                |s| {
                    s.run(|db| insert(db, 100));
                    s.execute("UPDATE counts SET n = n + 1000");
                    s.run(|db| insert(db, 200));
                },
            ),
        );
        let migrator = Migrator::new(&db, kept);
        migrator.up().await.unwrap();
        migrator.down(1).await.unwrap();
        assert_eq!(number(&db, "SELECT sum(n) FROM counts").await, 3313);

        Migrator::new(&db, one()).down(1).await.unwrap();
        raw::query::<(i64,)>("SELECT count(*) FROM counts")
            .one()
            .on(&db)
            .await
            .unwrap_err();
    }
}

/// In a block the steps run between its statements too.
#[tokio::test]
async fn a_step_in_a_block_runs_in_its_place() {
    for db in dbs("own_mg_rust_block").await {
        up(&db, 1, |s| {
            s.up_only(|s| {
                s.execute("CREATE TABLE counts (n integer)");
                s.run(|db| insert(db, 1));
                s.execute("UPDATE counts SET n = n + 10");
                s.run(|db| insert(db, 2));
            });
        })
        .await
        .unwrap();
        assert_eq!(number(&db, "SELECT sum(n) FROM counts").await, 13);
    }
}

/// What `run` did cannot be undone; `run_with_down` says how.
#[tokio::test]
async fn a_step_in_rust_is_reversed_by_its_own_way_back() {
    let one = Migrations::new().add(1, "one", F(|s| s.run(|db| insert(db, 1))));
    let refused = one.check_reversible().unwrap_err();
    assert!(
        matches!(refused, loco_orm::Error::Irreversible { .. }),
        "{refused}"
    );
    let two = Migrations::new().add(
        1,
        "two",
        F(|s| s.run_with_down(|db| insert(db, 1), |db| insert(db, 2))),
    );
    two.check_reversible().unwrap();
}

/// The plan names the steps in Rust, each where it runs.
#[tokio::test]
async fn the_plan_shows_the_steps_in_rust() {
    let db = sqlite().await;
    let one = Migrations::new().add(
        1,
        "one",
        F(|s| {
            s.say("hello");
            s.execute("SELECT 1");
            s.run(|db| insert(db, 1));
        }),
    );
    let plan = Migrator::new(&db, one).plan(Direction::Up, loco_orm::Dialect::Sqlite);
    let plan = plan.unwrap();
    assert_eq!(plan[1..3], ["-- say hello", "SELECT 1"]);
    assert!(plan[3].starts_with("-- run "), "{plan:?}");
    assert_eq!(plan.len(), 4);
}

/// So do the steps in a block, between its statements.
#[tokio::test]
async fn the_plan_shows_the_steps_of_a_block_in_order() {
    let db = sqlite().await;
    let one = Migrations::new().add(
        1,
        "one",
        F(|s| {
            s.up_only(|s| {
                s.execute("SELECT 1");
                s.say("hello");
                s.execute("SELECT 2");
                s.say("bye");
            });
        }),
    );
    let plan = Migrator::new(&db, one).plan(Direction::Up, loco_orm::Dialect::Sqlite);
    assert_eq!(
        plan.unwrap()[1..],
        ["SELECT 1", "-- say hello", "SELECT 2", "-- say bye"]
    );
}
