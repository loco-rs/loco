//! A SQLite table is made again for a change `ALTER TABLE` cannot do: nothing else of it may change.
use std::sync::{Arc, Mutex};

use loco_orm::migrate::reflect::Reflect;
use loco_orm::migrate::Event;
use loco_orm::{ConnectOptions, Dialect, Error};

use super::common::{dbs, sqlite, NoTx, F};
use super::*;

/// The rebuilt table keeps its views and triggers, and the run counts the statements that put them back.
#[tokio::test]
async fn the_views_and_triggers_of_a_table_stay() {
    let db = sqlite().await;
    run(
        &db,
        "CREATE TABLE books (id integer PRIMARY KEY AUTOINCREMENT NOT NULL, title varchar)",
    )
    .await;
    run(&db, "CREATE TABLE log (title varchar)").await;
    let all = || {
        Migrations::new()
            .add(
                1,
                "books",
                F(|s| {
                    s.create_table("books", |t| {
                        t.id();
                        t.string("title").null();
                    });
                }),
            )
            .add(
                2,
                "strict",
                F(|s| _ = s.change_column_null("books", "title", false)),
            )
    };
    run(&db, "DROP TABLE books").await;
    Migrator::new(&db, all()).up_to(1).await.unwrap();
    run(&db, "INSERT INTO books (title) VALUES ('a'), ('b'), ('c')").await;
    run(&db, "DELETE FROM books WHERE title = 'c'").await;
    run(&db, "CREATE VIEW titles AS SELECT title FROM books").await;
    run(&db, "CREATE VIEW ids AS SELECT id FROM books").await;
    run(
        &db,
        "CREATE TRIGGER logged AFTER INSERT ON books BEGIN INSERT INTO log VALUES (new.title); END",
    )
    .await;
    let counts = Arc::new(Mutex::new(Vec::new()));
    let seen = counts.clone();
    Migrator::new(&db, all())
        .on_event(move |e| {
            if let Event::OperationFinished { statements, .. } = e {
                seen.lock().unwrap().push(*statements);
            }
        })
        .up()
        .await
        .unwrap();
    run(&db, "INSERT INTO books (title) VALUES ('d')").await;
    assert_eq!(number(&db, "SELECT count(*) FROM titles").await, 3);
    assert_eq!(
        text(&db, "SELECT title FROM log").await.as_deref(),
        Some("d")
    );
    // The key of a deleted row is not given out again.
    assert_eq!(
        number(&db, "SELECT id FROM books WHERE title = 'd'").await,
        4
    );
    let plan = Migrator::new(&db, all())
        .plan(Direction::Up, Dialect::Sqlite)
        .unwrap();
    let start = plan.iter().position(|l| l.starts_with("-- 2")).unwrap();
    let planned = u32::try_from(plan.len() - start - 1).unwrap();
    // Two views and a trigger, each dropped and made.
    assert_eq!(*counts.lock().unwrap(), [planned + 6]);
}

/// So does a table without row ids.
#[tokio::test]
async fn a_table_without_row_ids_can_be_rebuilt() {
    let db = sqlite().await;
    up(&db, 1, |s| {
        s.create_table("words", |t| {
            t.options("WITHOUT ROWID");
            t.string("word").primary_key();
            t.integer("n").null();
        });
        s.execute("INSERT INTO words VALUES ('a', 1), ('b', 2)");
        s.change_column_null("words", "n", false);
    })
    .await
    .unwrap();
    assert_eq!(number(&db, "SELECT sum(n) FROM words").await, 3);
    let made = text(&db, "SELECT sql FROM sqlite_master WHERE name = 'words'")
        .await
        .unwrap();
    assert!(made.contains("WITHOUT ROWID"), "{made}");
}

/// The way back of a rebuild is a rebuild, in the plan too.
#[tokio::test]
async fn the_plan_back_rebuilds_the_table() {
    let db = sqlite().await;
    let all = Migrations::new()
        .add(
            1,
            "books",
            F(|s| {
                s.create_table("books", |t| {
                    t.id();
                    t.string("title").null();
                });
            }),
        )
        .add(
            2,
            "strict",
            F(|s| _ = s.change_column_null("books", "title", false)),
        );
    let plan = Migrator::new(&db, all)
        .plan(Direction::Down, Dialect::Sqlite)
        .unwrap();
    assert_eq!(plan[0], "-- 2 strict");
    assert!(
        plan.iter().any(|l| l.starts_with("CREATE TABLE")
            && l.contains("\"title\" varchar")
            && !l.contains("\"title\" varchar NOT NULL")),
        "{plan:#?}"
    );
    assert_eq!(plan.last().unwrap(), "DROP TABLE \"books\"");
}

/// Several changes to one table in one block.
#[tokio::test]
async fn a_bulk_change_does_each_of_its_parts() {
    for db in dbs("own_mg_bulk_parts").await {
        up(&db, 1, |s| {
            s.create_table("books", |t| {
                t.id();
                t.string("title").null();
                t.integer("old").null();
            });
            s.execute("INSERT INTO books (title) VALUES ('a')");
            s.change_table_bulk("books", |t| {
                t.integer("pages").default(3);
                t.rename("title", "name");
                t.change_null("name", false);
                t.remove("old");
            });
        })
        .await
        .unwrap();
        assert_eq!(
            number(
                &db,
                "SELECT CAST(pages AS bigint) FROM books WHERE name = 'a'"
            )
            .await,
            3
        );
        let failed = loco_orm::raw::execute("INSERT INTO books (pages) VALUES (1)")
            .run()
            .on(&db)
            .await;
        assert!(
            matches!(failed, Err(Error::NotNullViolation(_))),
            "{failed:?}"
        );
    }
}

/// A migration that makes no table again runs with the foreign keys on.
#[tokio::test]
async fn a_migration_keeps_to_the_foreign_keys() {
    let db = sqlite().await;
    up(&db, 1, |s| {
        s.create_table("authors", |t| {
            t.id();
        });
        s.create_table("books", |t| {
            t.references("author_id", "authors").foreign_key(false);
            t.foreign_key("authors").on_delete(OnDelete::Cascade);
        });
        s.execute("INSERT INTO authors (id) VALUES (1), (2)");
        s.execute("INSERT INTO books (author_id) VALUES (1), (2)");
    })
    .await
    .unwrap();
    up(&db, 2, |s| s.execute("DELETE FROM authors WHERE id = 1"))
        .await
        .unwrap();
    assert_eq!(number(&db, "SELECT count(*) FROM books").await, 1);
}

/// A migration outside a transaction is rolled back like any other.
#[tokio::test]
async fn a_migration_outside_a_transaction_goes_back() {
    for db in dbs("own_mg_outside").await {
        let one = || {
            Migrations::new().add(
                1,
                "one",
                NoTx(|s| {
                    s.create_table("books", |t| {
                        t.id();
                    });
                }),
            )
        };
        Migrator::new(&db, one()).up().await.unwrap();
        assert_eq!(Migrator::new(&db, one()).down(1).await.unwrap().len(), 1);
        assert!(!db.schema().table_exists("books").await.unwrap());
        assert_eq!(Migrator::new(&db, one()).up().await.unwrap().len(), 1);
    }
}

/// `down` written by hand is read alone: what `up` calls may be gone by then.
#[tokio::test]
async fn a_way_back_does_not_ask_the_way_there() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static GONE: AtomicBool = AtomicBool::new(false);
    let db = sqlite().await;
    let one = || {
        Migrations::new().add(
            1,
            "one",
            common::UpDown(
                |s| {
                    assert!(!GONE.load(Ordering::Relaxed), "`up` was asked");
                    s.create_table("books", |t| {
                        t.string("title");
                    });
                    s.create_table("shops", |t| {
                        t.string("name");
                    });
                },
                |s| {
                    s.say("back");
                    s.drop_table_with("books", |t| {
                        t.string("title");
                    });
                },
            ),
        )
    };
    Migrator::new(&db, one()).up().await.unwrap();
    GONE.store(true, Ordering::Relaxed);
    Migrator::new(&db, one()).down(1).await.unwrap();
    assert!(!db.schema().table_exists("books").await.unwrap());
}

fn articles(s: &mut Schema) {
    s.create_table("articles", |t| {
        t.id();
        t.string("title");
        t.string("kind").null();
        t.integer("length").null();
        t.check_constraint("not_kind", "title <> 'kind'");
        t.check_constraint("known", "KIND <> 'it''s kind' AND length(title) > 1");
        t.index("title").where_("title = 'kind2' OR kind = 'kind'");
    });
}

/// The SQL of the checks and the index condition of `articles`, as the database has them.
async fn conditions(db: &Db) -> String {
    let sql = if db.dialect() == Dialect::Sqlite {
        "SELECT group_concat(sql) FROM (SELECT sql FROM sqlite_master WHERE tbl_name = 'articles' ORDER BY name)"
    } else {
        "SELECT string_agg(sql, ',') FROM (SELECT pg_get_constraintdef(oid) AS sql FROM pg_constraint \
         WHERE conrelid = 'articles'::regclass UNION ALL SELECT indexdef FROM pg_indexes WHERE tablename = 'articles') s"
    };
    text(db, sql).await.unwrap()
}

/// A renamed column is followed in a check and in an index condition; a text, a function or a name in another case that
/// only looks like it is read as SQL reads it.
#[tokio::test]
async fn a_renamed_column_is_followed_where_it_is_a_column() {
    for db in dbs("rebuilt_renamed").await {
        up(&db, 1, articles).await.unwrap();
        let all = Migrations::new()
            .add(1, "articles", F(articles))
            .add(
                2,
                "rename",
                F(|s| s.rename_column("articles", "kind", "order")),
            )
            .add(
                3,
                "size",
                F(|s| s.rename_column("articles", "length", "size")),
            )
            .add(
                4,
                "null",
                F(|s| _ = s.change_column_null("articles", "title", true)),
            );
        let migrator = Migrator::new(&db, all);
        migrator.up().await.unwrap();
        let sql = conditions(&db).await;
        for kept in ["'kind'", "'it''s kind'", "length("] {
            assert!(sql.contains(kept), "{kept}: {sql}");
        }
        assert!(!sql.contains("'order'"), "{sql}");
        run(
            &db,
            "INSERT INTO articles (title, \"order\") VALUES ('order', 'x')",
        )
        .await;
        for refused in ["('kind', 'x')", "('ab', 'it''s kind')", "('a', 'x')"] {
            let sql = format!("INSERT INTO articles (title, \"order\") VALUES {refused}");
            let made = raw::execute(&sql).run().on(&db).await;
            assert!(
                matches!(made, Err(Error::CheckViolation(_))),
                "{refused}: {made:?}"
            );
        }
        run(&db, "DELETE FROM articles").await;
        migrator.down(3).await.unwrap();
        assert!(!conditions(&db).await.contains("order"));
        migrator.up().await.unwrap();
    }
}

/// A check that has the name of a removed column in a text stays.
#[tokio::test]
async fn a_check_that_only_quotes_the_name_of_a_removed_column_stays() {
    for db in dbs("rebuilt_removed").await {
        let all = Migrations::new().add(1, "articles", F(articles)).add(
            2,
            "remove",
            F(|s| {
                s.remove_check_constraint("articles", "known", "x");
                s.remove_column("articles", "kind");
            }),
        );
        Migrator::new(&db, all).up().await.unwrap();
        let made = raw::execute("INSERT INTO articles (title) VALUES ('kind')")
            .run()
            .on(&db)
            .await;
        assert!(matches!(made, Err(Error::CheckViolation(_))), "{made:?}");
    }
}

/// With the values written into the SQL, as with prepared statements.
#[tokio::test]
async fn a_table_is_made_again_without_prepared_statements() {
    type Named = (&'static str, fn(&mut Schema));
    let changes: [Named; 4] = [
        ("check", |s| {
            s.add_check_constraint("books", "positive", "a > 0");
        }),
        ("type", |s| {
            _ = s.change_column("books", "a", |c| _ = c.text())
        }),
        ("null", |s| _ = s.change_column_null("books", "a", false)),
        ("key", |s| _ = s.add_foreign_key("books", "shelves")),
    ];
    for (name, change) in changes {
        let mut left = Vec::new();
        for prepared in [true, false] {
            let options = ConnectOptions::new("sqlite::memory:").prepared_statements(prepared);
            let db = Db::connect_with(options).await.unwrap();
            run(
                &db,
                "CREATE TABLE shelves (id integer PRIMARY KEY NOT NULL)",
            )
            .await;
            run(
                &db,
                "CREATE TABLE books (id integer PRIMARY KEY NOT NULL, a integer, shelf_id integer)",
            )
            .await;
            run(&db, "INSERT INTO books VALUES (1, 5, NULL)").await;
            let all = Migrations::new().add(1, name, F(change));
            Migrator::new(&db, all).up().await.unwrap();
            assert_eq!(number(&db, "SELECT count(*) FROM books").await, 1);
            let made = "SELECT sql FROM sqlite_master WHERE name = 'books'";
            left.push(text(&db, made).await);
        }
        assert_eq!(left[0], left[1], "{name}");
    }
}

fn items(s: &mut Schema) {
    s.create_table("items", |t| {
        t.id();
        t.string("name").unique();
        t.integer("qty").check("qty >= 0").default(1);
        t.string("kind").default_sql("'a'");
        t.check_constraint("short", "length(name) < 100");
    });
    s.execute("CREATE TRIGGER quiet AFTER INSERT ON items BEGIN SELECT 1; END");
}

/// SQLite lets a key that is not the row id hold NULL: one read for a rebuild still may after it.
#[tokio::test]
async fn a_key_that_may_hold_null_still_may_after_a_rebuild() {
    let db = sqlite().await;
    run(
        &db,
        "CREATE TABLE words (word varchar PRIMARY KEY, n integer)",
    )
    .await;
    run(&db, "INSERT INTO words VALUES (NULL, 1), ('a', 2)").await;
    up(&db, 1, |s| _ = s.change_column_null("words", "n", false))
        .await
        .unwrap();
    let strict = "SELECT group_concat(name) FROM pragma_table_info('words') WHERE \"notnull\"";
    assert_eq!(text(&db, strict).await.as_deref(), Some("n"));
    assert_eq!(
        number(&db, "SELECT n FROM words WHERE word IS NULL").await,
        1
    );
}

/// A table that `execute` touched is read from the database for a rebuild, which changes none of its words.
#[tokio::test]
async fn a_table_read_from_the_database_keeps_its_words() {
    let db = sqlite().await;
    let all = || {
        Migrations::new().add(1, "items", F(items)).add(
            2,
            "note",
            F(|s| s.add_column("items", "note", |c| _ = c.text().null())),
        )
    };
    let made = "SELECT group_concat(sql, ';') FROM (SELECT sql FROM sqlite_master ORDER BY name)";
    let migrator = Migrator::new(&db, all());
    migrator.up_to(1).await.unwrap();
    let first = text(&db, made).await.unwrap();
    assert!(
        first.contains(r#""qty" integer DEFAULT 1 NOT NULL CHECK (qty >= 0)"#),
        "{first}"
    );
    migrator.up().await.unwrap();
    let second = text(&db, made).await;
    migrator.down(1).await.unwrap();
    assert_eq!(text(&db, made).await.as_ref(), Some(&first));
    migrator.up().await.unwrap();
    assert_eq!(text(&db, made).await, second);
}

/// A table with what `made` says: a statement of its own, or a constraint of the table.
struct People {
    /// `create_table` makes it, not `execute`.
    known: bool,
    made: &'static str,
}

impl Change for People {
    fn change(&self, s: &mut Schema) {
        let constraint = self.made.starts_with("UNIQUE");
        if self.known {
            s.create_table("people", |t| {
                t.integer("team");
                t.string("email");
                t.string("nick").null();
            });
        } else {
            let more = if constraint {
                self.made
            } else {
                "CHECK (team > 0)"
            };
            s.execute(&format!(
                "CREATE TABLE people (team integer NOT NULL, email varchar NOT NULL, \
                 nick varchar, {more})"
            ));
        }
        if !constraint {
            s.execute(self.made);
        }
    }
}

/// What `execute` wrote of a unique index or constraint compares as before after a rebuild, on the
/// way back too.
#[tokio::test]
async fn a_unique_index_keeps_its_collation() {
    for made in [
        "CREATE UNIQUE INDEX i ON people (email COLLATE NOCASE)",
        "CREATE UNIQUE INDEX i ON people (team, email COLLATE NOCASE DESC)",
        "CREATE UNIQUE INDEX i ON people (email COLLATE NOCASE) WHERE team = 1",
        "CREATE UNIQUE INDEX i ON people (lower(email) COLLATE NOCASE, team)",
        "UNIQUE (email COLLATE NOCASE)",
        "UNIQUE (team, email COLLATE NOCASE)",
    ] {
        for known in [true, false] {
            let constraint = made.starts_with("UNIQUE");
            if known && constraint {
                continue;
            }
            let db = sqlite().await;
            let all = || {
                Migrations::new()
                    .add(1, "people", People { known, made })
                    .add(
                        2,
                        "nick",
                        F(|s| _ = s.change_column_null("people", "nick", false)),
                    )
                    .add(3, "mail", F(|s| s.rename_column("people", "email", "mail")))
                    .add(
                        4,
                        "free",
                        F(|s| _ = s.change_column_null("people", "nick", true)),
                    )
            };
            let refused = async |step: &str| {
                let insert = |mail| {
                    raw::execute(&format!("INSERT INTO people VALUES (1, '{mail}', 'n')"))
                        .run()
                        .on(&db)
                };
                insert("ana@x").await.unwrap();
                let again = insert("ANA@X").await;
                assert!(
                    matches!(again, Err(Error::UniqueViolation(_))),
                    "{made}, known {known}, {step}: {again:?}"
                );
                run(&db, "DELETE FROM people").await;
            };
            let migrator = Migrator::new(&db, all());
            for version in 1..=4 {
                migrator.up_to(version).await.unwrap();
                refused(&format!("up {version}")).await;
            }
            for left in (1..4).rev() {
                migrator.down(1).await.unwrap();
                refused(&format!("down to {left}")).await;
            }
        }
    }
}

/// What a rebuild cannot write again stops it, and the table stays as it is.
#[tokio::test]
async fn a_table_a_rebuild_would_weaken_is_left_alone() {
    for columns in [
        "id integer PRIMARY KEY, email varchar UNIQUE ON CONFLICT REPLACE, nick varchar",
        "id integer PRIMARY KEY, email varchar, nick varchar, UNIQUE (email)ON\nCONFLICT IGNORE",
        "id integer PRIMARY KEY DESC, nick varchar",
        "email varchar, nick varchar, PRIMARY KEY (email COLLATE NOCASE)",
    ] {
        let db = sqlite().await;
        let table = "SELECT sql FROM sqlite_master WHERE name = 'people'";
        run(&db, &format!("CREATE TABLE people ({columns})")).await;
        let before = text(&db, table).await;
        let changed = up(&db, 1, |s| {
            s.change_column_null("people", "nick", false);
        })
        .await;
        assert!(
            matches!(changed, Err(Error::Unsupported { .. })),
            "{columns}: {changed:?}"
        );
        assert_eq!(text(&db, table).await, before);
    }
    // The words in a default or a comment are no clause.
    let db = sqlite().await;
    run(
        &db,
        "CREATE TABLE people (nick varchar DEFAULT 'on conflict' /* ON CONFLICT FAIL */)",
    )
    .await;
    up(&db, 1, |s| {
        s.change_column_null("people", "nick", false);
    })
    .await
    .unwrap();
}

/// `change_column` leaves a unique constraint and a check in place, in both databases.
#[tokio::test]
async fn a_changed_column_stays_unique_and_checked() {
    for db in dbs("rebuilt_unique").await {
        let all = Migrations::new()
            .add(
                1,
                "items",
                F(|s| {
                    s.create_table("items", |t| {
                        t.string("name").unique();
                        t.integer("qty").check("qty >= 0");
                    });
                }),
            )
            .add(
                2,
                "wider",
                F(|s| {
                    s.change_column("items", "name", |c| _ = c.text());
                    s.change_column("items", "qty", |c| _ = c.bigint());
                }),
            );
        Migrator::new(&db, all).up().await.unwrap();
        run(&db, "INSERT INTO items VALUES ('a', 1)").await;
        let insert = |sql| raw::execute(sql).run().on(&db);
        let twice = insert("INSERT INTO items VALUES ('a', 2)").await;
        assert!(matches!(twice, Err(Error::UniqueViolation(_))), "{twice:?}");
        let below = insert("INSERT INTO items VALUES ('b', -1)").await;
        assert!(matches!(below, Err(Error::CheckViolation(_))), "{below:?}");
    }
}

/// A view that a migration made is put back once, like one made by hand.
#[tokio::test]
async fn a_view_of_a_migration_stays() {
    let db = sqlite().await;
    let all = Migrations::new()
        .add(
            1,
            "books",
            F(|s| {
                s.create_table("books", |t| {
                    t.id();
                    t.string("title").null();
                });
                s.create_view("titles", "SELECT title FROM books");
            }),
        )
        .add(
            2,
            "strict",
            F(|s| _ = s.change_column_null("books", "title", false)),
        );
    let dropped = super::support::statements(&db);
    Migrator::new(&db, all).up().await.unwrap();
    assert_eq!(dropped.count("DROP VIEW"), 1, "{:?}", dropped.all());
    assert_eq!(number(&db, "SELECT count(*) FROM titles").await, 0);
}

/// Only the views the database has are put back: one dropped by hand stays away.
#[tokio::test]
async fn a_view_dropped_by_hand_stays_away() {
    let db = sqlite().await;
    let all = Migrations::new()
        .add(
            1,
            "books",
            F(|s| {
                s.create_table("books", |t| {
                    t.id();
                    t.string("title").null();
                });
                s.create_view("titles", "SELECT title FROM books");
            }),
        )
        .add(
            2,
            "strict",
            F(|s| _ = s.change_column_null("books", "title", false)),
        );
    let migrator = Migrator::new(&db, all);
    migrator.up_to(1).await.unwrap();
    run(&db, "DROP VIEW titles").await;
    migrator.up().await.unwrap();
    let views = "SELECT count(*) FROM sqlite_master WHERE type = 'view'";
    assert_eq!(number(&db, views).await, 0);
}

/// A bulk change keeps the triggers of the table too.
#[tokio::test]
async fn a_trigger_stays_in_a_bulk_change() {
    let db = sqlite().await;
    let all = Migrations::new()
        .add(
            1,
            "books",
            F(|s| {
                s.create_table("books", |t| {
                    t.id();
                    t.string("title").null();
                });
            }),
        )
        .add(
            2,
            "strict",
            F(|s| s.change_table_bulk("books", |t| _ = t.change_null("title", false))),
        );
    let migrator = Migrator::new(&db, all);
    migrator.up_to(1).await.unwrap();
    run(
        &db,
        "CREATE TRIGGER kept AFTER INSERT ON books BEGIN DELETE FROM books; END",
    )
    .await;
    migrator.up().await.unwrap();
    let triggers = "SELECT count(*) FROM sqlite_master WHERE name = 'kept'";
    assert_eq!(number(&db, triggers).await, 1);
}

/// A row whose parent is gone stops the rebuild, and the error names both tables.
#[tokio::test]
async fn a_row_without_its_parent_is_named() {
    let db = sqlite().await;
    let all = || {
        Migrations::new()
            .add(
                1,
                "tables",
                F(|s| {
                    s.create_table("books", |t| {
                        t.id();
                        t.string("title").null();
                    });
                    s.create_table("notes", |t| {
                        t.id();
                        t.references("book_id", "books").foreign_key(true);
                    });
                }),
            )
            .add(
                2,
                "strict",
                F(|s| _ = s.change_column_null("books", "title", false)),
            )
    };
    Migrator::new(&db, all()).up_to(1).await.unwrap();
    run(&db, "PRAGMA foreign_keys = OFF").await;
    run(&db, "INSERT INTO notes (book_id) VALUES (7)").await;
    run(&db, "PRAGMA foreign_keys = ON").await;
    let error = Migrator::new(&db, all()).up().await.unwrap_err();
    assert!(matches!(error, Error::ForeignKeyViolation(_)), "{error:?}");
    let said = error.to_string();
    let expected = "rows of `notes` reference missing rows of `books` after a table rebuild";
    assert!(said.contains(expected), "{said}");
}

/// The plan of `up` starts from an empty database, so a table made `if_not_exists` is made as described.
#[tokio::test]
async fn a_plan_of_up_starts_with_no_tables() {
    let db = sqlite().await;
    let all = Migrations::new()
        .add(
            1,
            "books",
            F(|s| {
                s.create_table("books", |t| {
                    t.id();
                    t.string("title").null();
                });
            }),
        )
        .add(
            2,
            "strict",
            F(|s| _ = s.change_column_null("books", "title", false)),
        )
        .add(
            3,
            "titles",
            F(|s| s.create_view("titles", "SELECT title FROM books")),
        );
    let plan = Migrator::new(&db, all).plan(Direction::Up, Dialect::Sqlite);
    let plan = plan.unwrap();
    let views = plan.iter().filter(|l| l.contains("VIEW")).count();
    assert_eq!(views, 1, "{plan:?}");
}
