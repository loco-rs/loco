//! What a SQLite table rebuild leaves as it was: the `AUTOINCREMENT` counter, rowids, triggers,
//! views, generated columns and the text of the defaults.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::{snapshot, UpDown, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::{raw, Db};

async fn sql(db: &Db, text: &str) {
    raw::execute(text).run().on(db).await.unwrap();
}

async fn number(db: &Db, q: &str) -> i64 {
    raw::query::<(i64,)>(q).one().on(db).await.unwrap().0
}

fn books(s: &mut Schema) {
    s.create_table("books", |t| {
        t.id();
        t.string("title").default("none");
        t.integer("pages").default(1);
    });
}

fn narrow(s: &mut Schema) {
    s.change_column("books", "title", |c| {
        c.string().limit(40).not_null().default("none");
    });
}

fn widen(s: &mut Schema) {
    s.change_column("books", "title", |c| {
        c.string().not_null().default("none");
    });
}

#[tokio::test]
async fn a_deleted_id_is_not_given_again() {
    for left in [2, 0] {
        let db = common::sqlite().await;
        let base = || Migrations::new().add(1, "books", F(books));
        Migrator::new(&db, base()).up().await.unwrap();
        for _ in 0..3 {
            sql(&db, "INSERT INTO books DEFAULT VALUES").await;
        }
        sql(&db, &format!("DELETE FROM books WHERE id > {left}")).await;
        let m = Migrator::new(&db, base().add(2, "narrow", UpDown(narrow, widen)));
        m.up().await.unwrap();
        m.down(1).await.unwrap();
        assert_eq!(
            number(
                &db,
                "SELECT COUNT(*) FROM sqlite_sequence WHERE name LIKE 'books%'"
            )
            .await,
            1
        );
        sql(&db, "INSERT INTO books DEFAULT VALUES").await;
        assert_eq!(number(&db, "SELECT max(id) FROM books").await, 4);
    }
}

#[tokio::test]
async fn a_table_without_a_key_keeps_its_rowids() {
    let db = common::sqlite().await;
    let base = || {
        Migrations::new().add(
            1,
            "tags",
            F(|s: &mut Schema| {
                s.create_table("tags", |t| {
                    t.string("name");
                });
            }),
        )
    };
    Migrator::new(&db, base()).up().await.unwrap();
    sql(&db, "INSERT INTO tags (name) VALUES ('a'), ('b'), ('c')").await;
    sql(&db, "DELETE FROM tags WHERE name = 'b'").await;
    let change = |s: &mut Schema| {
        s.change_column("tags", "name", |c| {
            c.string().limit(9);
        });
    };
    Migrator::new(&db, base().add(2, "change", F(change)))
        .up()
        .await
        .unwrap();
    assert_eq!(
        number(&db, "SELECT rowid FROM tags WHERE name = 'c'").await,
        3
    );
}

/// Everything `sqlite_master` holds of the test's own objects, word for word.
async fn master(db: &Db) -> Vec<String> {
    let rows: Vec<(String,)> = raw::query(
        "SELECT sql FROM sqlite_master WHERE sql IS NOT NULL \
         AND name NOT LIKE 'sqlite%' ORDER BY type, name",
    )
    .all()
    .on(db)
    .await
    .unwrap();
    rows.into_iter().map(|(sql,)| sql).collect()
}

#[tokio::test]
async fn foreign_keys_stay_in_the_order_they_were_written() {
    let db = common::sqlite().await;
    let base = || {
        Migrations::new()
            .add(
                1,
                "tables",
                F(|s: &mut Schema| {
                    for table in ["authors", "shops", "covers"] {
                        s.create_table(table, |t| {
                            t.id();
                        });
                    }
                    s.create_table("books", |t| {
                        t.id();
                        t.string("title").default("none");
                        t.references("author_id", "authors").foreign_key(true);
                        t.references("shop_id", "shops").foreign_key(true);
                        t.references("cover_id", "covers").foreign_key(true);
                    });
                }),
            )
            // After a statement of its own the tables are read back from the database.
            .add(
                2,
                "view",
                F(|s: &mut Schema| {
                    s.execute_with_down(
                        "CREATE VIEW titles AS SELECT title FROM books",
                        "DROP VIEW titles",
                    );
                }),
            )
    };
    Migrator::new(&db, base()).up().await.unwrap();
    let before = master(&db).await;
    let m = Migrator::new(&db, base().add(3, "narrow", UpDown(narrow, widen)));
    m.up().await.unwrap();
    let keys = |sql: &str| {
        let at = |table: &str| sql.find(&format!("REFERENCES \"{table}\"")).unwrap();
        (at("authors"), at("shops"), at("covers"))
    };
    let narrowed = master(&db).await;
    let books = narrowed
        .iter()
        .find(|s| s.starts_with("CREATE TABLE \"books\""))
        .unwrap();
    let (first, second, third) = keys(books);
    assert!(first < second && second < third, "{books}");
    m.down(1).await.unwrap();
    assert_eq!(master(&db).await, before);
}

/// Tables, triggers and views no migration operation describes.
const RAW: &[&str] = &[
    "CREATE TABLE logs (id integer PRIMARY KEY NOT NULL, book_id integer, \
     at datetime DEFAULT CURRENT_TIMESTAMP, n integer DEFAULT (1 + 1), w float DEFAULT 0)",
    "CREATE TABLE codes (code varchar NOT NULL PRIMARY KEY, size integer, \
     twice integer GENERATED ALWAYS AS (size * 2) STORED, \
     thrice integer GENERATED ALWAYS AS (size * 3) VIRTUAL) WITHOUT ROWID",
    "CREATE TRIGGER books_log AFTER INSERT ON books BEGIN \
     INSERT INTO logs (book_id) VALUES (new.id); END",
    "CREATE TRIGGER logs_page AFTER UPDATE ON logs BEGIN \
     UPDATE books SET pages = pages + 1 WHERE id = new.book_id; END",
    "CREATE VIEW long_books AS SELECT id, title FROM books WHERE pages > 1",
    "CREATE VIEW long_titles (name) AS\nSELECT title FROM long_books",
    "CREATE TRIGGER long_books_insert INSTEAD OF INSERT ON long_books BEGIN \
     INSERT INTO books (title, pages) VALUES (new.title, 2); END",
];

type Step = fn(&mut Schema);

#[tokio::test]
async fn triggers_views_and_generated_columns_come_back_as_they_were() {
    let steps: &[(&str, Step, Step)] = &[
        ("change_column on books", narrow, widen),
        (
            "add_column on books",
            |s| {
                s.add_column("books", "at", |c| {
                    c.datetime().null().default_sql("CURRENT_TIMESTAMP");
                });
            },
            |s| {
                s.remove_column("books", "at");
            },
        ),
        (
            "add_column generated on books",
            |s| {
                s.add_column("books", "double", |c| {
                    c.integer().generated("pages * 2");
                });
            },
            |s| {
                s.remove_column("books", "double");
            },
        ),
        (
            "add_foreign_key on logs",
            |s| {
                s.add_foreign_key("logs", "books").column("book_id");
            },
            |s| {
                s.remove_foreign_key("logs", "books").column("book_id");
            },
        ),
        (
            "add_check_constraint on codes",
            |s| {
                s.add_check_constraint("codes", "size_positive", "size > 0");
            },
            |s| {
                s.remove_check_constraint("codes", "size_positive", "size > 0");
            },
        ),
    ];
    for (name, up, down) in steps {
        let db = common::sqlite().await;
        let base = || {
            Migrations::new().add(
                1,
                "base",
                F(|s: &mut Schema| {
                    books(s);
                    for text in RAW {
                        s.execute(text);
                    }
                }),
            )
        };
        Migrator::new(&db, base()).up().await.unwrap();
        sql(&db, "INSERT INTO books (title) VALUES ('a'), ('b')").await;
        sql(&db, "INSERT INTO codes (code, size) VALUES ('x', 2)").await;
        let first = snapshot(&db).await;
        let m = Migrator::new(&db, base().add(2, "step", UpDown(*up, *down)));
        let mut before = Vec::new();
        for round in ["first", "second"] {
            m.up()
                .await
                .unwrap_or_else(|e| panic!("{name}, {round} up: {e}"));
            assert_eq!(number(&db, "SELECT COUNT(*) FROM logs").await, 2, "{name}");
            let up = master(&db).await;
            m.down(1)
                .await
                .unwrap_or_else(|e| panic!("{name}, {round} down: {e}"));
            assert_eq!(snapshot(&db).await, first, "{name}, {round} down");
            before.push((up, master(&db).await));
        }
        assert_eq!(before[0], before[1], "{name}");
        let text = before[0].1.join("\n");
        for sql in RAW.iter().filter(|sql| !sql.starts_with("CREATE TABLE")) {
            assert!(text.contains(sql), "{name}: {sql}\nis not in\n{text}");
        }
        assert!(text.contains("DEFAULT CURRENT_TIMESTAMP"), "{name}: {text}");
        // They still work.
        sql(&db, "INSERT INTO long_books (title) VALUES ('c')").await;
        sql(&db, "UPDATE logs SET n = 5").await;
        assert_eq!(number(&db, "SELECT COUNT(*) FROM logs").await, 3, "{name}");
        assert_eq!(
            number(&db, "SELECT COUNT(*) FROM long_titles").await,
            3,
            "{name}"
        );
        assert_eq!(
            number(&db, "SELECT twice + thrice FROM codes").await,
            10,
            "{name}"
        );
    }
}
