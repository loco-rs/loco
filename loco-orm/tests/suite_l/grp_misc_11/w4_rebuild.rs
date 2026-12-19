//! W4: the SQLite table rebuild (SPEC §10.6) — data, indexes and views survive,
//! foreign keys are checked before commit, tables changed by `execute` are refused,
//! and the generated range/length checks map to typed errors.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::{snapshot, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::{raw, Db, Error};

fn base(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
        t.string("name").limit(10);
        t.integer("rank").default(1);
    });
    s.create_table("posts", |t| {
        t.id();
        t.references("author_id", "authors").foreign_key(true);
        t.string("title");
        t.text("body").null();
    });
    s.add_index("posts", "title");
    s.create_view(
        "post_titles",
        "SELECT p.title, a.name FROM posts p JOIN authors a ON a.id = p.author_id",
    );
}

async fn seeded() -> Db {
    let db = common::sqlite().await;
    Migrator::new(&db, Migrations::new().add(1, "base", F(base)))
        .up()
        .await
        .unwrap();
    raw::execute("INSERT INTO authors (name) VALUES ('ann'), ('bob')")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "INSERT INTO posts (author_id, title, body) VALUES (1, 'one', 'x'), (2, 'two', NULL)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    db
}

async fn titles(db: &Db) -> Vec<(String, String)> {
    raw::query("SELECT title, name FROM post_titles ORDER BY title")
        .all()
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn data_indexes_and_views_survive() {
    let db = seeded().await;
    let before = titles(&db).await;
    // The column removed on `up` is added by a migration, so the replayed schema knows it.
    let migrations = Migrations::new()
        .add(1, "base", F(base))
        .add(
            2,
            "title_upper",
            F(|s| {
                s.add_column("posts", "title_upper", |c| {
                    c.string().null();
                });
            }),
        )
        .add(
            3,
            "rebuilds",
            F(|s| {
                s.change_column_null("posts", "body", false)
                    .backfill(String::new());
                s.change_column_default("authors", "rank", 1, 5);
                s.add_check_constraint("authors", "rank_positive", "rank > 0");
                s.remove_column_with("posts", "title_upper", |c| {
                    c.string().null();
                });
            }),
        );
    let m = Migrator::new(&db, migrations);
    m.up().await.unwrap();
    assert_eq!(titles(&db).await, before);
    let (body,): (String,) = raw::query("SELECT body FROM posts WHERE title = 'two'")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(body, "");
    let snap = snapshot(&db).await;
    assert!(
        snap.iter().any(|l| l.contains("index_posts_on_title")),
        "{snap:#?}"
    );
    assert!(!snap.iter().any(|l| l.contains("title_upper")), "{snap:#?}");
    let err = raw::execute("UPDATE authors SET rank = 0")
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::CheckViolation(_)), "{err:?}");
    raw::execute("INSERT INTO authors (name) VALUES ('cy')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (rank,): (i64,) = raw::query("SELECT rank FROM authors WHERE name = 'cy'")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rank, 5);
    // Foreign keys are back on after the rebuild.
    let err = raw::execute("INSERT INTO posts (author_id, title, body) VALUES (99, 't', '')")
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::ForeignKeyViolation(_)), "{err:?}");

    m.down(1).await.unwrap();
    assert_eq!(titles(&db).await, before);
}

#[tokio::test]
async fn foreign_keys_are_checked_before_commit() {
    let db = seeded().await;
    raw::execute("PRAGMA foreign_keys = OFF")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO posts (author_id, title) VALUES (42, 'orphan')")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("PRAGMA foreign_keys = ON")
        .run()
        .on(&db)
        .await
        .unwrap();
    let before = snapshot(&db).await;
    let migrations = Migrations::new().add(1, "base", F(base)).add(
        2,
        "rebuild_posts",
        F(|s| {
            s.change_column_null("posts", "title", true);
        }),
    );
    let err = Migrator::new(&db, migrations).up().await.unwrap_err();
    assert!(matches!(err, Error::ForeignKeyViolation(_)), "{err:?}");
    assert_eq!(snapshot(&db).await, before);
}

#[tokio::test]
async fn tables_changed_by_execute_are_reflected_live() {
    let db = common::sqlite().await;
    let migrations = Migrations::new()
        .add(1, "base", F(base))
        .add(
            2,
            "raw",
            F(|s| {
                s.execute_with_down(
                    "ALTER TABLE posts ADD COLUMN extra INTEGER",
                    "ALTER TABLE posts DROP COLUMN extra",
                );
            }),
        )
        .add(
            3,
            "rebuild_posts",
            F(|s| {
                s.change_column_null("posts", "title", true);
            }),
        );
    // D1178: the catalog no longer describes `posts`, so the rebuild reads the live table
    // (and so keeps the column `execute` added).
    Migrator::new(&db, migrations).up().await.unwrap();
    let (sql,): (String,) = raw::query("SELECT sql FROM sqlite_master WHERE name = 'posts'")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert!(sql.contains("extra"), "{sql}");
}

#[tokio::test]
async fn sqlite_has_no_range_or_length_checks() {
    // Rails' SQLite3 adapter emits no length or integer-range CHECK, and SQLite accepts the write (D1861): the
    // column holds what it is given. PostgreSQL raises (`ValueTooLong` / `ValueOutOfRange`), see kpi12_sval.
    let db = seeded().await;
    let n = raw::execute("INSERT INTO authors (name) VALUES ('abcdefghijk')")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 1);
    let n = raw::execute("UPDATE authors SET rank = 3000000000")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert!(n >= 1);
}

#[tokio::test]
async fn add_enum_value_rebuilds_the_check() {
    let db = common::sqlite().await;
    let migrations = Migrations::new()
        .add(
            1,
            "base",
            F(|s| {
                s.create_enum("mood", ["happy", "sad"]);
                s.create_table("people", |t| {
                    t.id();
                    t.enum_native("mood", "mood");
                });
            }),
        )
        .add(2, "ok", UpOnlyEnum);
    let m = Migrator::new(&db, migrations);
    m.up_to(1).await.unwrap();
    raw::execute("INSERT INTO people (mood) VALUES ('happy')")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert!(raw::execute("INSERT INTO people (mood) VALUES ('ok')")
        .run()
        .on(&db)
        .await
        .is_err());
    m.up().await.unwrap();
    raw::execute("INSERT INTO people (mood) VALUES ('ok')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (n,): (i64,) = raw::query("SELECT COUNT(*) FROM people")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 2);
}

struct UpOnlyEnum;
impl Change for UpOnlyEnum {
    fn change(&self, s: &mut Schema) {
        s.add_enum_value("mood", "ok");
    }
}
