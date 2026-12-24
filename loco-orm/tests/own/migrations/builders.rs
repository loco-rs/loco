//! What the schema calls of a migration do, on both databases.
use std::cell::RefCell;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Compat;
use loco_orm::{Dialect, Error};

use super::common::{dbs, sqlite, F};
use super::{number, run, text, up};

async fn sql(change: fn(&mut Schema), dialect: Dialect) -> loco_orm::Result<Vec<String>> {
    let db = sqlite().await;
    let one = Migrations::new().add(1, "one", F(change));
    let mut plan = Migrator::new(&db, one).plan(Direction::Up, dialect)?;
    plan.remove(0);
    Ok(plan)
}

#[tokio::test]
async fn an_index_sorts_each_column_named_desc() {
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let made = sql(
            |s| {
                let index = s.add_index("posts", ["a", "b", "c"]);
                index.desc("a").desc("b").desc("a");
            },
            dialect,
        );
        let made = made.await.unwrap();
        assert!(
            made[0].ends_with(r#"("a" DESC, "b" DESC, "c")"#),
            "{made:?}"
        );
    }
}

/// `t` in `change_table` answers for the table as it is, with what the block did above.
#[tokio::test]
async fn change_table_sees_the_live_table() {
    for db in dbs("own_mg_live").await {
        up(&db, 1, |s| {
            for name in ["authors", "editors"] {
                s.create_table(name, |t| {
                    t.id();
                });
            }
            s.create_table("books", |t| {
                t.string("title");
                t.index(["title"]);
                t.bigint("author_id").null();
                t.bigint("editor_id").null();
                t.foreign_key("authors").name("fk_author");
                t.foreign_key("editors").name("fk_editor");
            });
        })
        .await
        .unwrap();
        up(&db, 2, |s| {
            s.change_table("books", |t| {
                let mut seen = vec![
                    ("title", t.column_exists("title")),
                    ("no pages", !t.column_exists("pages")),
                    ("title index", t.index_exists("title")),
                    ("no author index", !t.index_exists("author_id")),
                    ("authors key", t.foreign_key_exists("authors")),
                    ("editors key", t.foreign_key_exists("editors")),
                    ("no shops key", !t.foreign_key_exists("shops")),
                    ("editor_id key", t.foreign_key_exists_on("editor_id")),
                    ("no title key", !t.foreign_key_exists_on("title")),
                ];
                t.remove_foreign_key("editors").name("fk_editor");
                seen.push(("authors key stays", t.foreign_key_exists("authors")));
                seen.push(("editors key gone", !t.foreign_key_exists("editors")));
                SEEN.set(seen);
            });
        })
        .await
        .unwrap();
        // The body is recorded twice; the last time it is answered from the database.
        let wrong: Vec<_> = SEEN.take().into_iter().filter(|(_, ok)| !ok).collect();
        assert!(wrong.is_empty(), "{:?}: {wrong:?}", db.dialect());
    }
}

thread_local! {
    static SEEN: RefCell<Vec<(&'static str, bool)>> = const { RefCell::new(Vec::new()) };
}

/// `Migration[5.1]` fills the NULLs when a column with a default becomes NOT NULL; later releases do not.
#[tokio::test]
async fn only_old_migrations_fill_nulls_on_change_column() {
    for db in dbs("own_mg_nulls").await {
        up(&db, 1, |s| {
            s.create_table("books", |t| {
                t.string("title").null();
            });
        })
        .await
        .unwrap();
        run(&db, "INSERT INTO books (title) VALUES (NULL)").await;
        const NULLS: &str = "SELECT count(*) FROM books WHERE title IS NULL";

        let refused = up(&db, 2, |s| {
            s.change_column("books", "title", |c| {
                c.string().not_null().default("none");
            });
        });
        let refused = refused.await.unwrap_err();
        assert!(matches!(refused, Error::NotNullViolation(_)), "{refused:?}");

        up(&db, 3, |s| {
            s.compat(Compat::V5_1);
            s.change_column("books", "title", |c| {
                c.string().null().default("none");
            });
        })
        .await
        .unwrap();
        assert_eq!(number(&db, NULLS).await, 1, "still nullable");

        up(&db, 4, |s| {
            s.compat(Compat::V5_1);
            s.change_column("books", "title", |c| {
                c.string().not_null().default("none");
            });
        })
        .await
        .unwrap();
        assert_eq!(
            text(&db, "SELECT title FROM books").await.as_deref(),
            Some("none")
        );
    }
}

/// A name the database would cut short is refused before anything runs, whichever call it is in.
#[tokio::test]
async fn a_name_that_is_too_long_is_refused() {
    const LONG: &str = "a123456789012345678901234567890123456789012345678901234567890123456789";
    let calls: [fn(&mut Schema); 5] = [
        |s| s.remove_column("books", LONG),
        |s| {
            s.change_column_null("books", LONG, true);
        },
        |s| {
            s.change_column_default("books", LONG, 1, 2);
        },
        |s| {
            s.change_table_bulk("books", |t| {
                t.string("name");
                t.string(LONG);
            });
        },
        |s| {
            s.change_table_bulk(LONG, |t| {
                t.string("name");
                t.string("title");
            });
        },
    ];
    for (i, call) in calls.into_iter().enumerate() {
        let all = Migrations::new().add(1, "one", F(call));
        let refused = format!(
            "{:?}",
            all.recorded(1, Direction::Up).map_err(|e| e.to_string())
        );
        assert!(refused.contains("is too long (70 bytes)"), "{i}: {refused}");
        let refused = sql(call, Dialect::Postgres).await;
        let refused = format!("{:?}", refused.map_err(|e| e.to_string()));
        assert!(refused.contains("is too long (70 bytes)"), "{i}: {refused}");
    }
}
