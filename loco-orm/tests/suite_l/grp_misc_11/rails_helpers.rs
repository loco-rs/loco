//! `remove_columns`, `say`, `say_with_time`, `suppress_messages` and the options of
//! `add_enum_value`.

#![allow(clippy::panic, clippy::unwrap_used)]

use super::common;

use common::{dbs, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Event, Migrator, RecordedOp};
use loco_orm::prelude::*;
use loco_orm::{raw, Reflect};
use std::sync::{Arc, Mutex};

fn posts(s: &mut Schema) {
    s.create_table("posts", |t| {
        t.id();
        t.string("title");
        t.integer("likes").default(0);
        t.integer("shares").default(0);
    });
    s.execute("INSERT INTO posts (title) VALUES ('kept')");
}

async fn columns(db: &Db) -> Vec<String> {
    let found = db.schema().columns("posts").await.unwrap();
    found.into_iter().map(|c| c.name).collect()
}

fn without_counts(s: &mut Schema) {
    s.remove_columns_with("posts", ["likes", "shares"], |c| {
        c.integer().default(0);
    });
}

#[tokio::test]
async fn remove_columns_takes_them_all_and_the_definition_brings_them_back() {
    for db in dbs("remove_columns").await {
        let migrations = Migrations::new().add(1, "posts", UpOnlyPosts).add(
            2,
            "without_counts",
            F(without_counts),
        );
        let migrator = Migrator::new(&db, migrations);
        migrator.up().await.unwrap();
        assert_eq!(columns(&db).await, ["id", "title"]);
        migrator.down(1).await.unwrap();
        assert_eq!(columns(&db).await, ["id", "title", "likes", "shares"]);
        let row: (String, i32, i32) = raw::query("SELECT title, likes, shares FROM posts")
            .one()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(row, ("kept".to_owned(), 0, 0));
    }
}

struct UpOnlyPosts;
impl Change for UpOnlyPosts {
    fn change(&self, s: &mut Schema) {
        posts(s);
    }
}

#[tokio::test]
async fn remove_columns_without_a_definition_is_irreversible_and_one_alter_table() {
    for db in dbs("remove_columns_plain").await {
        let migrations = Migrations::new().add(1, "posts", UpOnlyPosts).add(
            2,
            "without_counts",
            F(|s| s.remove_columns("posts", ["likes", "shares"])),
        );
        let migrator = Migrator::new(&db, migrations);
        let plan = migrator.plan(Direction::Up, Dialect::Postgres).unwrap();
        assert_eq!(
            plan.last().unwrap(),
            r#"ALTER TABLE "posts" DROP COLUMN "likes", DROP COLUMN "shares""#
        );
        migrator.up().await.unwrap();
        assert_eq!(columns(&db).await, ["id", "title"]);
        let error = migrator.down(1).await.unwrap_err();
        assert!(matches!(error, Error::Irreversible { .. }), "{error}");
        assert_eq!(columns(&db).await, ["id", "title"]);
    }
}

#[tokio::test]
async fn remove_columns_needs_a_column() {
    for db in dbs("remove_columns_none").await {
        let migrations =
            Migrations::new().add(1, "nothing", F(|s| s.remove_columns("posts", [""; 0])));
        let error = Migrator::new(&db, migrations).up().await.unwrap_err();
        assert!(error.to_string().contains("at least one column"), "{error}");
    }
}

fn talkative(s: &mut Schema) {
    s.say("Making posts");
    s.create_table("posts", |t| {
        t.id();
        t.string("title");
    });
    s.say_subitem("made");
    s.up_only(|s| {
        s.say_with_time("Filling posts", |s| {
            s.execute("INSERT INTO posts (title) VALUES ('a')");
            s.suppress_messages(|s| {
                s.say("not written");
                s.say_with_time("nor this", |s| {
                    s.execute("INSERT INTO posts (title) VALUES ('b')");
                });
            });
        });
    });
}

/// The lines, with the seconds of a `-> 0.0012s` left out.
fn without_times(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .map(|line| {
            let took = line
                .strip_prefix("   -> ")
                .and_then(|l| l.strip_suffix('s'))
                .is_some_and(|l| l.parse::<f64>().is_ok());
            if took {
                "   -> TIME".to_owned()
            } else {
                line.clone()
            }
        })
        .collect()
}

#[tokio::test]
async fn messages_are_written_once_when_the_migration_gets_there() {
    for db in dbs("say").await {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let hear = Arc::clone(&heard);
        let migrations = Migrations::new().add(1, "talkative", F(talkative));
        let migrator = Migrator::new(&db, migrations)
            .verbose(true)
            .on_event(move |event| {
                if let Event::Message { version, line } = event {
                    assert_eq!(*version, 1);
                    hear.lock().unwrap().push(line.clone());
                }
            });
        migrator.up().await.unwrap();
        let up = [
            "-- Making posts",
            "   -> made",
            "-- Filling posts",
            "   -> TIME",
        ];
        let lines = std::mem::take(&mut *heard.lock().unwrap());
        assert_eq!(without_times(&lines), up);
        let written = without_times(&migrator.take_messages());
        assert!(written[0].starts_with("== 1 "), "{written:?}");
        assert_eq!(written[1..5], up);
        assert!(written[5].starts_with("== 1 "), "{written:?}");
        // Suppressing the messages does not suppress the work.
        let (rows,): (i64,) = raw::query("SELECT count(*) FROM posts")
            .one()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows, 2);

        migrator.down(1).await.unwrap();
        let lines = std::mem::take(&mut *heard.lock().unwrap());
        assert_eq!(lines, ["   -> made", "-- Making posts"]);
    }
}

#[tokio::test]
async fn a_timed_block_is_timed_going_down_too() {
    for db in dbs("say_down").await {
        let migrations = Migrations::new().add(
            1,
            "timed",
            F(|s| {
                s.say_with_time("Tables", |s| {
                    s.create_table("a", |t| {
                        t.id();
                    });
                });
            }),
        );
        let migrator = Migrator::new(&db, migrations).verbose(true);
        migrator.up().await.unwrap();
        migrator.take_messages();
        migrator.down(1).await.unwrap();
        let written = without_times(&migrator.take_messages());
        assert_eq!(written[1..3], ["-- Tables", "   -> TIME"]);
    }
}

fn statuses(s: &mut Schema) {
    s.create_enum("status", ["draft", "published"]);
    s.create_table("posts", |t| {
        t.id();
        t.enum_native("status", "status");
    });
}

fn more_statuses(s: &mut Schema) {
    s.add_enum_value_with("status", "review", |v| {
        v.before("published");
    });
    s.add_enum_value_with("status", "it's new", |v| {
        v.after("draft");
    });
    s.add_enum_value_with("status", "draft", |v| {
        v.if_not_exists();
    });
    s.add_enum_value("status", "archived");
}

#[tokio::test]
async fn an_enum_value_goes_before_or_after_another() {
    for db in dbs("enum_place").await {
        let migrations = Migrations::new().add(1, "statuses", F(statuses)).add(
            2,
            "more_statuses",
            F(more_statuses),
        );
        Migrator::new(&db, migrations).up().await.unwrap();
        if db.dialect() == Dialect::Postgres {
            let labels: Vec<(String,)> = raw::query(
                "SELECT enumlabel::text FROM pg_enum \
                 WHERE enumtypid = 'status'::regtype ORDER BY enumsortorder",
            )
            .all()
            .on(&db)
            .await
            .unwrap();
            let labels: Vec<&str> = labels.iter().map(|(l,)| l.as_str()).collect();
            assert_eq!(
                labels,
                ["draft", "it's new", "review", "published", "archived"]
            );
        }
        for status in ["review", "it''s new", "archived"] {
            raw::execute(&format!("INSERT INTO posts (status) VALUES ('{status}')"))
                .run()
                .on(&db)
                .await
                .unwrap();
        }
        assert!(raw::execute("INSERT INTO posts (status) VALUES ('other')")
            .run()
            .on(&db)
            .await
            .is_err());
    }
}

#[tokio::test]
async fn an_enum_value_cannot_go_before_and_after() {
    for db in dbs("enum_both").await {
        for (options, message) in [
            (
                F(|s: &mut Schema| {
                    s.add_enum_value_with("status", "x", |v| {
                        v.before("draft").after("draft");
                    });
                }),
                "Cannot have both :before and :after",
            ),
            (
                F(|s: &mut Schema| {
                    s.add_enum_value_with("status", "x", |v| {
                        v.after("missing");
                    });
                }),
                "missing",
            ),
        ] {
            let migrations = Migrations::new()
                .add(1, "statuses", F(statuses))
                .add(2, "more", options);
            let error = Migrator::new(&db, migrations).up().await.unwrap_err();
            assert!(format!("{error:?}").contains(message), "{error:?}");
        }
    }
}

#[test]
fn the_new_operations_are_recorded() {
    let mut s = Schema::new();
    s.remove_columns("posts", ["a", "b"]);
    s.say_with_time("m", |s| s.say("n"));
    assert_eq!(
        s.operations(),
        [
            "remove_columns posts.a, b",
            "say_with_time m",
            "say n",
            "say_with_time m"
        ]
    );
    assert!(matches!(
        &s.recorded()[0],
        RecordedOp::RemoveColumns { names, columns: None, .. } if names == &["a", "b"]
    ));
}
