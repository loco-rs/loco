//! SQLite rebuilds a table from what ran in this database, in the order it ran there.
use loco_orm::migrate::prelude::*;
use loco_orm::{raw, Db};

use super::common::{dbs, F};
use super::{number, text};

fn posts() -> Migrations {
    Migrations::new().add(
        1,
        "posts",
        F(|s| {
            s.create_table("late_posts", |t| {
                t.id();
                t.string("title");
                t.string("legacy").null();
                t.integer("stars").null();
            });
        }),
    )
}

fn no_legacy(all: Migrations) -> Migrations {
    all.add(
        3,
        "no_legacy",
        F(|s| {
            s.remove_column_with("late_posts", "legacy", |c| {
                c.string().null();
            });
        }),
    )
}

fn free_title(all: Migrations) -> Migrations {
    all.add(
        2,
        "free_title",
        F(|s| {
            s.change_column_null("late_posts", "title", true);
        }),
    )
}

async fn post(db: &Db) {
    let sql = "INSERT INTO late_posts (title) VALUES ('a')";
    raw::execute(sql).run().on(db).await.unwrap();
}

async fn up(db: &Db, all: Migrations) {
    Migrator::new(db, all).up().await.unwrap();
}

async fn has(db: &Db, column: &str) -> bool {
    raw::execute(&format!("SELECT late_posts.{column} FROM late_posts"))
        .run()
        .on(db)
        .await
        .is_ok()
}

/// A branch merged late brings a migration older than the last one that ran.
#[tokio::test]
async fn an_older_migration_leaves_what_a_newer_one_removed() {
    for db in dbs("own_mg_late").await {
        up(&db, no_legacy(posts())).await;
        post(&db).await;
        up(&db, free_title(no_legacy(posts()))).await;
        assert!(!has(&db, "legacy").await);
        let none = "INSERT INTO late_posts (title) VALUES (NULL)";
        raw::execute(none).run().on(&db).await.unwrap();
        raw::execute("DELETE FROM late_posts WHERE title IS NULL")
            .run()
            .on(&db)
            .await
            .unwrap();
        // Reverting the newer one alone keeps what the older one did.
        let migrator = Migrator::new(&db, free_title(no_legacy(posts())));
        migrator.run(3, Direction::Down).await.unwrap();
        assert!(has(&db, "legacy").await);
        raw::execute(none).run().on(&db).await.unwrap();
        assert_eq!(number(&db, "SELECT count(*) FROM late_posts").await, 2);
        assert_eq!(text(&db, "SELECT max(legacy) FROM late_posts").await, None);
    }
}

/// What a newer one changed of a column stays too.
#[tokio::test]
async fn an_older_migration_keeps_a_newer_default() {
    for db in dbs("own_mg_late_default").await {
        let newer = || {
            posts().add(
                3,
                "five",
                F(|s| s.change_column_default_to("late_posts", "stars", 5)),
            )
        };
        up(&db, newer()).await;
        up(&db, free_title(newer())).await;
        post(&db).await;
        assert_eq!(number(&db, "SELECT stars FROM late_posts").await, 5);
    }
}

/// The one that changed the table ran, and its file is gone.
#[tokio::test]
async fn a_migration_that_is_gone_from_the_code_stays_applied() {
    for db in dbs("own_mg_gone").await {
        up(&db, no_legacy(posts())).await;
        post(&db).await;
        let free = posts().add(
            4,
            "free",
            F(|s| {
                s.change_column_null("late_posts", "title", true);
            }),
        );
        up(&db, free).await;
        assert!(!has(&db, "legacy").await);
        assert_eq!(number(&db, "SELECT count(*) FROM late_posts").await, 1);
    }
}

/// One that waits has done nothing yet.
#[tokio::test]
async fn a_rollback_does_nothing_of_one_that_waits() {
    for db in dbs("own_mg_waits").await {
        let all = || {
            no_legacy(posts()).add(
                2,
                "more",
                F(|s| {
                    s.add_column("late_posts", "extra", |c| {
                        c.string().null();
                    });
                    s.add_index("late_posts", ["title"]);
                }),
            )
        };
        up(&db, no_legacy(posts())).await;
        post(&db).await;
        Migrator::new(&db, all()).down(1).await.unwrap();
        assert!(has(&db, "legacy").await && !has(&db, "extra").await);
        up(&db, all()).await;
        assert!(!has(&db, "legacy").await && has(&db, "extra").await);
        assert_eq!(number(&db, "SELECT count(*) FROM late_posts").await, 1);
    }
}

/// SQLite would rebuild the table and change nothing.
#[tokio::test]
async fn changing_a_column_that_is_gone_is_an_error() {
    let changes: [fn(&mut Schema); 3] = [
        |s| {
            s.change_column_null("late_posts", "legacy", false);
        },
        |s| s.change_column_default_to("late_posts", "legacy", "x"),
        |s| {
            s.change_column("late_posts", "legacy", |c| {
                c.text();
            });
        },
    ];
    for db in dbs("own_mg_late_none").await {
        up(&db, no_legacy(posts())).await;
        for change in changes {
            let late = no_legacy(posts()).add(2, "late", F(change));
            let error = Migrator::new(&db, late).up().await.unwrap_err();
            assert!(error.to_string().contains("legacy"), "{error}");
        }
    }
}
