//! What the schema calls of a migration do, on both databases.
use std::cell::RefCell;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Compat;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Dialect, Error};

use super::common::{dbs, sqlite, F};
use super::{number, run, text, up};

type Change = fn(&mut Schema);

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
    let calls: [fn(&mut Schema); 6] = [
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
        |s| {
            s.change_table("books", |t| t.remove_exclusion_constraint_named(LONG));
        },
    ];
    for (i, call) in calls.into_iter().enumerate() {
        let all = Migrations::new().add(1, "one", F(call));
        let refused = format!(
            "{:?}",
            all.recorded(1, Direction::Up).map_err(|e| e.to_string())
        );
        assert!(
            refused.contains("is too long (70 characters)"),
            "{i}: {refused}"
        );
        let refused = sql(call, Dialect::Postgres).await;
        let refused = format!("{:?}", refused.map_err(|e| e.to_string()));
        assert!(
            refused.contains("is too long (70 characters)"),
            "{i}: {refused}"
        );
    }
}

/// Two keys to one table: the column says which one goes.
#[tokio::test]
async fn change_table_removes_the_key_of_the_column_named() {
    let books: fn(&mut Schema) = |s| {
        s.create_table("authors", |t| {
            t.id();
        });
        s.create_table("books", |t| {
            t.bigint("author_id").null();
            t.bigint("editor_id").null();
            t.foreign_key("authors").column("author_id").name("fk_a");
            t.foreign_key("authors").column("editor_id").name("fk_e");
        });
    };
    let change: fn(&mut Schema) = |s| {
        s.change_table("books", |t| {
            t.remove_foreign_key("authors").column("editor_id");
            SEEN.set(vec![
                ("author_id key stays", t.foreign_key_exists_on("author_id")),
                ("editor_id key gone", !t.foreign_key_exists_on("editor_id")),
            ]);
        });
    };
    for db in dbs("own_mg_two_keys").await {
        let all = Migrations::new()
            .add(1, "books", F(books))
            .add(2, "change", F(change));
        Migrator::new(&db, all).up().await.unwrap();
        let wrong: Vec<_> = SEEN.take().into_iter().filter(|(_, ok)| !ok).collect();
        assert!(wrong.is_empty(), "{:?}: {wrong:?}", db.dialect());
        run(&db, "INSERT INTO books (editor_id) VALUES (7)").await;
        let orphan = "INSERT INTO books (author_id) VALUES (7)";
        raw::execute(orphan).run().on(&db).await.unwrap_err();
    }
}

/// Rails `raise_on_if_exist_options`.
#[test]
fn change_table_refuses_if_exists() {
    let calls: [(&str, Change); 6] = [
        ("if_exists", |s| {
            s.change_table("books", |t| {
                t.remove_index("title").if_exists();
            })
        }),
        ("if_not_exists", |s| {
            s.change_table("books", |t| {
                t.index("title").if_not_exists();
            })
        }),
        ("if_exists", |s| {
            s.change_table("books", |t| {
                t.remove_foreign_key("authors").if_exists();
            })
        }),
        ("if_not_exists", |s| {
            s.change_table("books", |t| {
                t.foreign_key("authors").if_not_exists();
            })
        }),
        ("if_exists", |s| {
            s.change_table("books", |t| {
                t.remove_reference("author", "authors").if_exists();
            })
        }),
        ("if_not_exists", |s| {
            s.change_table("books", |t| {
                t.references("author", "authors").if_not_exists();
            })
        }),
    ];
    for (i, (option, call)) in calls.into_iter().enumerate() {
        let all = Migrations::new().add(1, "one", F(call));
        let refused = all.recorded(1, Direction::Up).err().map(|e| e.to_string());
        let wanted = format!("Option {option} will be ignored");
        assert!(
            refused.as_ref().is_some_and(|e| e.contains(&wanted)),
            "{i}: {refused:?}"
        );
    }
}

#[tokio::test]
async fn a_limit_is_for_text_and_binary_columns() {
    let table = |change: fn(&mut Schema)| sql(change, Dialect::Postgres);
    table(|s| {
        s.create_table("books", |t| {
            t.string("a").limit(5);
            t.text("b").limit(5);
            t.binary("c").limit(5);
        });
    })
    .await
    .unwrap();
    let refused = table(|s| {
        s.create_table("books", |t| {
            t.integer("a").limit(5);
        });
    });
    let refused = refused.await.unwrap_err().to_string();
    assert!(refused.contains("column a: limit() applies"), "{refused}");
}

#[tokio::test]
async fn a_column_is_removed_only_if_it_is_there() {
    for db in dbs("own_mg_maybe").await {
        up(&db, 1, |s| {
            s.create_table("books", |t| {
                t.id();
                t.string("title").null();
            });
        })
        .await
        .unwrap();
        for version in 2..=3 {
            up(&db, version, |s| {
                s.remove_column_if_exists("books", "title")
            })
            .await
            .unwrap();
            let left = db.columns_hash("books").await.unwrap();
            assert_eq!(left.len(), 1, "{:?} {version}", db.dialect());
            db.clear_schema_cache();
        }
    }
}

/// `2-1` is an expression, `-1.5` a number.
#[tokio::test]
async fn a_default_may_be_an_expression_of_digits() {
    for db in dbs("own_mg_default").await {
        up(&db, 1, |s| {
            s.create_table("counts", |t| {
                t.id();
                t.integer("a").default_sql("2-1");
                t.double("b").default_sql("-1.5");
            });
        })
        .await
        .unwrap();
        run(&db, "INSERT INTO counts (id) VALUES (1)").await;
        let sql = "SELECT count(*) FROM counts WHERE a = 1 AND b = -1.5";
        assert_eq!(number(&db, sql).await, 1, "{:?}", db.dialect());
    }
}

/// An operator class and a written order belong to the column they name, and to PostgreSQL.
#[tokio::test]
async fn an_index_option_belongs_to_its_column() {
    for (dialect, wanted) in [
        (
            Dialect::Postgres,
            r#"("a" text_pattern_ops, "b" DESC NULLS LAST, "c")"#,
        ),
        (Dialect::Sqlite, r#"("a", "b", "c")"#),
    ] {
        let made = sql(
            |s| {
                let index = s.add_index("books", ["a", "b", "c"]);
                index.opclass("a", "text_pattern_ops");
                index.order("b", "DESC NULLS LAST");
            },
            dialect,
        );
        let made = made.await.unwrap();
        assert!(made[0].ends_with(wanted), "{made:?}");
    }
}

#[tokio::test]
async fn an_operator_class_is_a_name_with_parameters() {
    let calls: [(Change, bool); 6] = [
        (|s| opclass(s, "gist_trgm_ops(siglen = 32)"), true),
        (|s| opclass(s, "gist_trgm_ops(siglen = )"), false),
        (|s| opclass(s, "gist_trgm_ops( = 32)"), false),
        (|s| opclass(s, "gist_trgm_ops(siglen, x = 32)"), false),
        (|s| opclass(s, "gist_trgm_ops(siglen = 1); --"), false),
        (|s| opclass(s, "desc"), false),
    ];
    for (i, (call, taken)) in calls.into_iter().enumerate() {
        let made = sql(call, Dialect::Postgres).await;
        assert_eq!(made.is_ok(), taken, "{i}: {made:?}");
    }
}

fn opclass(s: &mut Schema, class: &str) {
    s.add_index("books", "title").opclass("title", class);
}

#[tokio::test]
async fn an_index_expression_has_every_column_given() {
    let calls: [(Change, bool); 3] = [
        (|s| lowered(s, "lower(name)"), false),
        (|s| lowered(s, "account_id, lower(name)"), true),
        (|s| lowered(s, "\"ACCOUNT_ID\", lower(name)"), true),
    ];
    for dialect in [Dialect::Postgres, Dialect::Sqlite] {
        for (i, (call, taken)) in calls.into_iter().enumerate() {
            let made = sql(call, dialect).await;
            assert_eq!(made.is_ok(), taken, "{i}: {made:?}");
        }
    }
}

fn lowered(s: &mut Schema, expression: &str) {
    s.add_index("projects", ["account_id"])
        .expression(expression)
        .unique();
}

#[tokio::test]
async fn the_columns_of_an_index_may_be_a_list_made_at_run_time() {
    let made = sql(
        |s| {
            let names: Vec<String> = ["a", "b"].map(str::to_owned).into();
            s.add_index("posts", names);
        },
        Dialect::Sqlite,
    );
    let made = made.await.unwrap();
    assert!(made[0].ends_with(r#"("a", "b")"#), "{made:?}");
}

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

/// `create_table(name, as: relation)`.
#[tokio::test]
async fn a_table_is_made_from_a_query() {
    for db in dbs("own_mg_as_query").await {
        up(&db, 1, |s| {
            s.create_table("authors", |t| {
                t.id();
                t.string("name");
            });
            s.execute("INSERT INTO authors (name) VALUES ('it''s Ann'), ('Bob')");
            let some = Author::filter(Author::name.eq("it's Ann"));
            s.create_table_as_query("chosen", &some);
        })
        .await
        .unwrap();
        let name = text(&db, "SELECT name FROM chosen").await;
        assert_eq!(name.as_deref(), Some("it's Ann"));
    }
}

/// A query one database cannot run makes the table in the other.
#[tokio::test]
async fn a_table_from_a_query_is_made_where_the_query_runs() {
    let call: fn(&mut Schema) = |s| {
        s.create_table_as_query(
            "firsts",
            &Author::filter(Author::name.ne("")).distinct_on(Author::name),
        );
    };
    let made = sql(call, Dialect::Postgres).await.unwrap();
    assert!(made[0].contains("DISTINCT ON"), "{made:?}");
    let refused = sql(call, Dialect::Sqlite).await.unwrap_err();
    assert!(
        matches!(refused, loco_orm::Error::Unsupported { .. }),
        "{refused:?}"
    );
}
