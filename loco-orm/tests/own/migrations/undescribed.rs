//! `if_exists` and `if_not_exists` on a table whose definition `execute()` changed, or that no
//! migration made: the database decides, and a step that did nothing is not undone.
use std::collections::BTreeSet;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::Reflect;
use loco_orm::migrate::{Event, Mark};
use loco_orm::{raw, ConnectOptions, Db, Dialect};

use super::common::{dbs, pg_database, sqlite, NoTx, UpDown, F};
use super::support::Log;
use super::{number, run, text};

type Call = fn(&mut Schema);

fn notes(s: &mut Schema) {
    s.create_table("notes", |t| {
        t.id();
        t.string("body").null();
    });
    s.execute("CREATE INDEX hand ON notes (body)");
}

/// The names of the columns of `table`.
async fn columns(db: &Db, table: &str) -> Vec<String> {
    let columns = db.schema().columns(table).await.unwrap();
    columns.into_iter().map(|c| c.name).collect()
}

/// Every table with its rows, in no order: what has to be the same before and after.
pub(super) async fn picture(db: &Db) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for table in db.schema().tables().await.unwrap() {
        if table == "schema_migrations" || table == "ar_internal_metadata" {
            continue;
        }
        let found = db.schema().table(&table).await.unwrap().unwrap();
        out.insert(format!("table {table}"));
        let mut names = Vec::new();
        for c in found.columns {
            let (ty, null, default) = (&c.sql_type, c.null, &c.default);
            out.insert(format!("{table}.{}: {ty} {null} {default:?}", c.name));
            names.push(format!("coalesce(CAST(\"{}\" AS text), '-')", c.name));
        }
        for i in found.indexes {
            out.insert(format!(
                "{table} index {} {:?} {}",
                i.name, i.columns, i.unique
            ));
        }
        for f in found.foreign_keys {
            out.insert(format!("{table} key {:?} {}", f.columns, f.to_table));
        }
        for c in found.checks {
            out.insert(format!("{table} check {:?} {}", c.name, c.expression));
        }
        names.sort();
        let sql = format!("SELECT {} FROM \"{table}\"", names.join(" || ',' || "));
        for (row,) in raw::query::<(String,)>(&sql).all().on(db).await.unwrap() {
            out.insert(format!("{table} row {row}"));
        }
    }
    if db.dialect() == Dialect::Postgres {
        for e in db.schema().enums().await.unwrap() {
            out.insert(format!("enum {} {:?}", e.name, e.values));
        }
        let sql = "SELECT 'schema ' || nspname FROM pg_namespace WHERE nspname LIKE 'un\\_%'";
        for (name,) in raw::query::<(String,)>(sql).all().on(db).await.unwrap() {
            out.insert(name);
        }
    }
    out
}

/// The [`picture`] and the extensions, of a database that no other test uses.
async fn all_of(db: &Db) -> BTreeSet<String> {
    let mut out = picture(db).await;
    let sql = "SELECT 'extension ' || extname FROM pg_extension";
    for (name,) in raw::query::<(String,)>(sql).all().on(db).await.unwrap() {
        out.insert(name);
    }
    out
}

/// A table with one of everything.
fn full(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
    });
    s.create_table("editors", |t| {
        t.id();
    });
    s.create_table("notes", |t| {
        t.id();
        t.string("body").null();
        t.integer("spare").null();
        t.index("body");
        t.references("author_id", "authors")
            .null()
            .foreign_key(true);
        t.references("maker_id", "authors").null();
        t.check_constraint("short", "length(body) < 100");
        t.timestamps();
    });
    s.create_table("empty", |t| {
        t.id();
        t.string("name");
    });
}

const ROWS: &str = "INSERT INTO notes (body, created_at, updated_at) \
                    VALUES ('kept', '2024-01-02 03:04:05', '2024-01-02 03:04:05')";

/// The operations with a condition; whether each finds something to do in `full`.
const CASES: [(&str, bool, Call); 23] = [
    ("add_column", false, |s| {
        s.add_column_if_not_exists("notes", "body", |c| {
            c.string().null().index();
        });
    }),
    ("add_column new", true, |s| {
        s.add_column_if_not_exists("notes", "extra", |c| {
            c.string().null().index();
        });
    }),
    ("add_index", false, |s| {
        s.add_index("notes", "body").if_not_exists();
    }),
    ("add_index new", true, |s| {
        s.add_index("notes", "spare").if_not_exists();
    }),
    ("add_index, the name taken", false, |s| {
        s.add_index("empty", "name")
            .name("index_notes_on_body")
            .if_not_exists();
    }),
    ("remove_index", false, |s| {
        s.remove_index("notes", "nope").if_exists();
    }),
    ("remove_index there", true, |s| {
        s.remove_index("notes", "body").if_exists();
    }),
    ("add_foreign_key", false, |s| {
        s.add_foreign_key("notes", "authors").if_not_exists();
    }),
    ("add_foreign_key new", true, |s| {
        s.add_foreign_key("notes", "authors")
            .column("maker_id")
            .if_not_exists();
    }),
    ("remove_foreign_key", false, |s| {
        s.remove_foreign_key("notes", "editors").if_exists();
    }),
    ("remove_foreign_key there", true, |s| {
        s.remove_foreign_key("notes", "authors").if_exists();
    }),
    ("add_check", false, |s| {
        s.add_check_constraint_if_not_exists("notes", "short", "length(body) < 100");
    }),
    ("add_check new", true, |s| {
        s.add_check_constraint_if_not_exists("notes", "long", "length(body) > 1");
    }),
    ("remove_check", false, |s| {
        s.remove_check_constraint_if_exists("notes", "nope", "length(body) < 9");
    }),
    ("remove_check there", true, |s| {
        s.remove_check_constraint_if_exists("notes", "short", "length(body) < 100");
    }),
    ("add_reference", false, |s| {
        s.add_reference("notes", "author_id", "authors")
            .null()
            .foreign_key(true)
            .if_not_exists();
    }),
    ("add_reference new", true, |s| {
        s.add_reference("notes", "editor_id", "editors")
            .null()
            .foreign_key(true)
            .if_not_exists();
    }),
    ("remove_reference", false, |s| {
        s.remove_reference("notes", "editor_id", "editors")
            .null()
            .foreign_key(true)
            .if_exists();
    }),
    ("remove_reference there", true, |s| {
        s.remove_reference("notes", "author_id", "authors")
            .null()
            .foreign_key(true)
            .if_exists();
    }),
    ("create_table", false, |s| {
        s.create_table_if_not_exists("notes", |t| {
            t.id();
            t.string("body").null().index();
        });
    }),
    ("create_table new", true, |s| {
        s.create_table_if_not_exists("fresh", |t| {
            t.id();
            t.string("body").null().index();
        });
    }),
    ("drop_table", false, |s| {
        s.drop_table_with_if_exists("nope", |t| {
            t.id();
        });
    }),
    ("drop_table there", true, |s| {
        s.drop_table_with_if_exists("empty", |t| {
            t.id();
            t.string("name");
        });
    }),
];

/// How the tables came to be.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Made {
    /// A migration made them, and nothing else touched them.
    Described,
    /// A migration made them, and `execute()` changed them.
    Executed,
    /// No migration made them: the one that did is gone from the code.
    Elsewhere,
}

fn earlier(made: Made) -> Migrations {
    let all = Migrations::new();
    match made {
        Made::Described => all.add(1, "full", F(full)),
        Made::Executed => all.add(
            1,
            "full",
            F(|s| {
                full(s);
                s.execute("CREATE INDEX hand ON notes (body, spare)");
                s.execute("UPDATE empty SET name = name");
            }),
        ),
        Made::Elsewhere => all,
    }
}

/// Every kind, whoever made the table: what has nothing to do changes nothing on either way, and
/// what did something is undone.
#[tokio::test]
async fn every_kind_is_decided_and_undone() {
    for made in [Made::Described, Made::Executed, Made::Elsewhere] {
        for transaction in [true, false] {
            let name = format!("own_mg_un_kind_{made:?}_{transaction}").to_lowercase();
            for db in dbs(&name).await {
                let first = if made == Made::Elsewhere {
                    Migrations::new().add(1, "gone", F(full))
                } else {
                    earlier(made)
                };
                Migrator::new(&db, first).up().await.unwrap();
                run(&db, ROWS).await;
                let before = picture(&db).await;
                for (what, acts, call) in CASES {
                    let at = format!("{made:?} {transaction} {:?} {what}", db.dialect());
                    let all = || {
                        if transaction {
                            earlier(made).add(2, "then", F(call))
                        } else {
                            earlier(made).add(2, "then", NoTx(call))
                        }
                    };
                    let up = Migrator::new(&db, all()).up().await;
                    up.unwrap_or_else(|e| panic!("{at}: {e}"));
                    let between = picture(&db).await;
                    assert_eq!(between != before, acts, "{at}: {between:#?}");
                    let down = Migrator::new(&db, all()).run(2, Direction::Down).await;
                    down.unwrap_or_else(|e| panic!("{at}: {e}"));
                    let after = picture(&db).await;
                    assert!(
                        after == before,
                        "{at}: {:#?}",
                        after.symmetric_difference(&before).collect::<Vec<_>>()
                    );
                }
            }
        }
    }
}

/// Types, schemas and extensions are PostgreSQL's alone.
#[tokio::test]
async fn types_schemas_and_extensions_are_decided_and_undone() {
    let calls: [(&str, bool, Call); 9] = [
        ("create_enum", false, |s| s.create_enum("mood", ["a", "b"])),
        ("create_enum new", true, |s| s.create_enum("tint", ["a"])),
        ("drop_enum there", true, |s| {
            s.drop_enum_if_exists("mood", ["a", "b"]);
        }),
        ("create_schema", false, |s| {
            s.create_schema_if_not_exists("un_one");
        }),
        ("create_schema new", true, |s| {
            s.create_schema_if_not_exists("un_two");
        }),
        ("drop_schema", false, |s| s.drop_schema_if_exists("un_nope")),
        ("drop_schema there", true, |s| {
            s.drop_schema_if_exists("un_one");
        }),
        ("enable_extension", false, |s| {
            s.enable_extension("plpgsql");
        }),
        ("disable_extension", false, |s| {
            s.disable_extension("hstore");
        }),
    ];
    let Some((db, _)) = pg_database("un_types").await else {
        return;
    };
    run(&db, "CREATE TYPE mood AS ENUM ('a', 'b')").await;
    run(&db, "CREATE SCHEMA un_one").await;
    let before = all_of(&db).await;
    for (what, acts, call) in calls {
        let all = || Migrations::new().add(1, "one", F(call));
        Migrator::new(&db, all()).up().await.unwrap();
        assert_eq!(all_of(&db).await != before, acts, "{what}");
        Migrator::new(&db, all()).down(1).await.unwrap();
        assert_eq!(all_of(&db).await, before, "{what}");
    }
}

/// The column is there, so neither way changes it, and its rows stay.
#[tokio::test]
async fn a_column_that_was_there_stays() {
    let again: Call = |s| {
        s.add_column_if_not_exists("notes", "body", |c| {
            c.string().null();
        });
    };
    for db in dbs("own_mg_un_column").await {
        // Two migrations say so; neither made it.
        let all = || {
            Migrations::new()
                .add(1, "notes", F(notes))
                .add(2, "again", F(again))
                .add(3, "and again", F(again))
        };
        Migrator::new(&db, all()).up().await.unwrap();
        run(&db, "INSERT INTO notes (body) VALUES ('kept')").await;
        Migrator::new(&db, all()).redo(2).await.unwrap();
        Migrator::new(&db, all()).down(2).await.unwrap();
        assert_eq!(columns(&db, "notes").await, ["id", "body"]);
        let body = text(&db, "SELECT body FROM notes").await;
        assert_eq!(body.as_deref(), Some("kept"));
    }
}

/// Two migrations add the same column: the first made it, and only the first takes it away.
#[tokio::test]
async fn the_migration_that_made_a_column_removes_it() {
    let add: Call = |s| {
        s.add_column_if_not_exists("notes", "extra", |c| {
            c.string().null();
        });
    };
    for db in dbs("own_mg_un_twice").await {
        let all = || {
            Migrations::new()
                .add(1, "notes", F(notes))
                .add(2, "first", F(add))
                .add(3, "second", F(add))
        };
        Migrator::new(&db, all()).up().await.unwrap();
        Migrator::new(&db, all()).down(1).await.unwrap();
        assert_eq!(columns(&db, "notes").await, ["id", "body", "extra"]);
        Migrator::new(&db, all()).down(1).await.unwrap();
        assert_eq!(columns(&db, "notes").await, ["id", "body"]);
    }
}

/// `execute()` before the conditional step, in the same migration: the step sees what it did.
/// Names change in between, and on the way down everything goes back in turn.
#[tokio::test]
async fn several_steps_of_one_migration_see_each_other() {
    let mixed: Call = |s| {
        s.execute_with_down(
            "ALTER TABLE notes ADD COLUMN raw varchar",
            "ALTER TABLE notes DROP COLUMN raw",
        );
        s.add_column_if_not_exists("notes", "raw", |c| {
            c.string().null();
        });
        s.add_column_if_not_exists("notes", "extra", |c| {
            c.string().null();
        });
        s.add_index("notes", "raw").name("by_raw").if_not_exists();
        s.rename_column("notes", "extra", "more");
        s.add_column_if_not_exists("notes", "extra", |c| {
            c.string().null();
        });
        s.add_index("notes", "raw").name("by_raw").if_not_exists();
        s.rename_table("notes", "papers");
        s.add_column_if_not_exists("papers", "more", |c| {
            c.string().null();
        });
        s.remove_index("papers", "body").name("hand").if_exists();
    };
    for transaction in [true, false] {
        for db in dbs(&format!("own_mg_un_mixed_{transaction}")).await {
            let all = || {
                let all = Migrations::new().add(1, "notes", F(notes));
                if transaction {
                    all.add(2, "mixed", F(mixed))
                } else {
                    all.add(2, "mixed", NoTx(mixed))
                }
            };
            Migrator::new(&db, all()).up_to(1).await.unwrap();
            run(&db, "INSERT INTO notes (body) VALUES ('kept')").await;
            let before = picture(&db).await;
            Migrator::new(&db, all()).up().await.unwrap();
            let mut made = columns(&db, "papers").await;
            made.sort();
            assert_eq!(made, ["body", "extra", "id", "more", "raw"]);
            let between = picture(&db).await;
            Migrator::new(&db, all()).redo(1).await.unwrap();
            assert_eq!(picture(&db).await, between);
            Migrator::new(&db, all()).down(1).await.unwrap();
            assert_eq!(picture(&db).await, before);
        }
    }
}

/// A `down` written by hand does what it says, and asks the database too.
#[tokio::test]
async fn a_written_down_is_decided_by_the_database() {
    for db in dbs("own_mg_un_down").await {
        let all = || {
            Migrations::new().add(1, "notes", F(notes)).add(
                2,
                "written",
                UpDown(
                    |s| {
                        s.remove_column_if_exists("notes", "nope");
                        s.add_column_if_not_exists("notes", "extra", |c| {
                            c.string().null();
                        });
                    },
                    |s| {
                        s.remove_column_if_exists("notes", "extra");
                        s.remove_column_if_exists("notes", "extra");
                        s.add_index("notes", "body").name("hand").if_not_exists();
                    },
                ),
            )
        };
        Migrator::new(&db, all()).up_to(1).await.unwrap();
        let before = picture(&db).await;
        Migrator::new(&db, all()).up().await.unwrap();
        assert_eq!(columns(&db, "notes").await, ["id", "body", "extra"]);
        Migrator::new(&db, all()).down(1).await.unwrap();
        assert_eq!(picture(&db).await, before);
    }
}

fn two_columns(s: &mut Schema) {
    s.add_column_if_not_exists("notes", "body", |c| {
        c.string().null();
    });
    s.add_column_if_not_exists("notes", "extra", |c| {
        c.string().null();
    });
}

/// A ledger made before there was a column for it gets one, and keeps its rows. What ran before is
/// not known: nothing is dropped, and a warning says so.
#[tokio::test]
async fn an_older_ledger_is_kept_and_its_objects_are_left() {
    for db in dbs("own_mg_un_older").await {
        run(
            &db,
            "CREATE TABLE schema_migrations (version bigint PRIMARY KEY, name text NOT NULL, \
             applied_at timestamp NOT NULL, dirty boolean NOT NULL DEFAULT false, \
             completed_operations integer NOT NULL DEFAULT 0)",
        )
        .await;
        run(
            &db,
            "CREATE TABLE notes (id integer PRIMARY KEY, body varchar, extra varchar)",
        )
        .await;
        run(&db, "INSERT INTO notes VALUES (1, 'kept', 'too')").await;
        run(
            &db,
            "INSERT INTO schema_migrations VALUES (1, 'notes', '2024-01-02 03:04:05', false, 1), \
             (2, 'two', '2024-01-02 03:04:05', false, 2)",
        )
        .await;
        let all = || {
            Migrations::new()
                .add(1, "notes", F(notes))
                .add(2, "two", F(two_columns))
                .add(
                    3,
                    "plain",
                    F(|s| s.execute_with_down("SELECT 1", "SELECT 1")),
                )
        };
        // A migration with no condition leaves the ledger as it is.
        Migrator::new(&db, all()).up().await.unwrap();
        assert_eq!(columns(&db, "schema_migrations").await.len(), 5);
        Migrator::new(&db, all()).down(1).await.unwrap();

        let log = Log::default();
        let to = log.clone();
        let migrator = Migrator::new(&db, all()).on_event(move |event| {
            if let Event::ObjectLeft { object, .. } = event {
                to.push(object.clone());
            }
        });
        migrator.down(1).await.unwrap();
        assert_eq!(log.all(), ["column notes.extra", "column notes.body"]);
        assert_eq!(columns(&db, "notes").await, ["id", "body", "extra"]);
        assert_eq!(
            number(&db, "SELECT count(*) FROM schema_migrations").await,
            1
        );

        // Now it runs, and what it does is kept.
        Migrator::new(&db, all()).up_to(2).await.unwrap();
        assert_eq!(columns(&db, "schema_migrations").await.len(), 6);
        let kept = "SELECT conditional_operations FROM schema_migrations WHERE version = ";
        assert_eq!(text(&db, &format!("{kept}1")).await, None);
        assert_eq!(
            text(&db, &format!("{kept}2")).await.as_deref(),
            Some("skipped column notes.body\nskipped column notes.extra\n")
        );
        let quiet = Migrator::new(&db, all()).on_event(|event| {
            assert!(!matches!(event, Event::ObjectLeft { .. }), "{event:?}");
        });
        quiet.down(1).await.unwrap();
        assert_eq!(columns(&db, "notes").await, ["id", "body", "extra"]);
    }
}

/// A schema load does not run the migrations it names: what they did is not known.
#[tokio::test]
async fn a_loaded_schema_loses_nothing() {
    for db in dbs("own_mg_un_loaded").await {
        let all = || {
            Migrations::new()
                .add(1, "notes", F(notes))
                .add(2, "two", F(two_columns))
        };
        let log = Log::default();
        let to = log.clone();
        let migrator = Migrator::new(&db, all()).on_event(move |event| {
            if let Event::ObjectLeft { line, .. } = event {
                to.push(line.clone());
            }
        });
        migrator
            .load_schema(|s| {
                s.create_table("notes", |t| {
                    t.id();
                    t.string("body").null();
                    t.string("extra").null();
                });
                s.add_index("notes", "body").name("hand");
            })
            .await
            .unwrap();
        run(&db, "INSERT INTO notes (body, extra) VALUES ('a', 'b')").await;
        let before = picture(&db).await;
        migrator.down(1).await.unwrap();
        assert_eq!(picture(&db).await, before);
        let said = log.all().join("\n");
        assert!(
            said.contains("column notes.extra was left as it is"),
            "{said}"
        );
        // Run again, it finds both.
        migrator.up().await.unwrap();
        migrator.down(1).await.unwrap();
        assert_eq!(picture(&db).await, before);
    }
}

/// Outside a transaction what a step did is written before it runs, so that one that stopped half
/// way and was repaired is rolled back like any other.
#[tokio::test]
async fn a_migration_that_stopped_half_way_keeps_what_it_did() {
    let half: Call = |s| {
        two_columns(s);
        s.execute_with_down("INSERT INTO nowhere VALUES (1)", "SELECT 1");
    };
    for db in dbs("own_mg_un_half").await {
        let all = || {
            Migrations::new()
                .add(1, "notes", F(notes))
                .add(2, "half", NoTx(half))
        };
        let migrator = Migrator::new(&db, all());
        migrator.up_to(1).await.unwrap();
        let before = picture(&db).await;
        migrator.up().await.unwrap_err();
        let stopped = migrator.stopped(Direction::Up).await.unwrap().unwrap();
        assert_eq!(stopped.completed.len(), 2, "{stopped:?}");
        assert_eq!(stopped.remaining.len(), 1, "{stopped:?}");
        migrator.repair(2, Mark::Applied).await.unwrap();
        migrator.down(1).await.unwrap();
        assert_eq!(picture(&db).await, before);
    }
}

/// Table names with a prefix, and a ledger with a name of its own.
#[tokio::test]
async fn prefixed_tables_are_decided_too() {
    for db in dbs("own_mg_un_prefix").await {
        run(
            &db,
            "CREATE TABLE app_notes (id integer PRIMARY KEY NOT NULL, body varchar)",
        )
        .await;
        let before = picture(&db).await;
        let names = loco_orm::migrate::TableNames::new("app_", "");
        let migrator =
            Migrator::new(&db, Migrations::new().add(1, "two", F(two_columns))).table_names(&names);
        migrator.up().await.unwrap();
        assert_eq!(columns(&db, "app_notes").await, ["id", "body", "extra"]);
        migrator.down(1).await.unwrap();
        let mut after = picture(&db).await;
        // The ledger has the prefix too.
        after.retain(|line| !line.contains("app_schema_migrations") && !line.contains("app_ar_"));
        assert_eq!(after, before);
    }
}

/// SQLite reads the quoted name of a column that is not there as a text, as in Rails.
/// `strict_strings` refuses it, as PostgreSQL does.
#[tokio::test]
async fn strict_strings_refuses_an_index_on_a_missing_column() {
    let calls: [Call; 4] = [
        |s| {
            s.add_index("notes", "nope");
        },
        |s| {
            s.add_index("notes", ["body", "nope"]).if_not_exists();
        },
        |s| {
            s.execute("SELECT 1");
            s.add_index("notes", "nope");
        },
        |s| {
            s.create_table("others", |t| {
                t.id();
                t.index("nope");
            });
        },
    ];
    let options = ConnectOptions::new("sqlite::memory:").strict_strings(true);
    let db = Db::connect_with(options).await.unwrap();
    for made in [false, true] {
        let earlier = || {
            let all = Migrations::new();
            if made {
                all.add(1, "notes", F(notes))
            } else {
                all
            }
        };
        if made {
            run(&db, "DROP TABLE notes").await;
            run(&db, "DELETE FROM schema_migrations").await;
            Migrator::new(&db, earlier()).up().await.unwrap();
        } else {
            run(
                &db,
                "CREATE TABLE notes (id integer PRIMARY KEY, body varchar)",
            )
            .await;
        }
        for call in calls {
            let error = Migrator::new(&db, earlier().add(2, "bad", F(call)))
                .up()
                .await
                .unwrap_err()
                .to_string();
            assert!(error.contains("nope"), "{error}");
        }
    }
}

/// `DROP INDEX` does not name the table, which SQLite rebuilds next: the index stays away.
#[tokio::test]
async fn an_index_execute_drops_is_not_put_back_by_a_rebuild() {
    for tx in [true, false] {
        let db = sqlite().await;
        let all = || {
            let all = Migrations::new().add(
                1,
                "create",
                F(|s| {
                    s.create_table("notes", |t| {
                        t.string("body").null().index();
                    });
                }),
            );
            let drop = |s: &mut Schema| {
                s.execute_with_down("DROP INDEX index_notes_on_body", "SELECT 1");
                s.add_check_constraint("notes", "short", "length(body) < 9");
            };
            if tx {
                all.add(2, "drop", F(drop))
            } else {
                all.add(2, "drop", NoTx(drop))
            }
        };
        Migrator::new(&db, all()).up().await.unwrap();
        let now = picture(&db).await;
        assert!(
            !now.iter().any(|line| line.contains("index_notes_on_body")),
            "{now:#?}"
        );
    }
}

/// As the guide says: a default brings the timestamps back on a table with rows.
#[tokio::test]
async fn timestamps_come_back_on_rows_with_a_default() {
    for db in dbs("own_mg_un_stamps").await {
        for with_default in [false, true] {
            run(&db, "DROP TABLE IF EXISTS schema_migrations").await;
            run(&db, "DROP TABLE IF EXISTS audits").await;
            let all = || {
                let all = Migrations::new().add(
                    1,
                    "create",
                    F(|s| {
                        s.create_table("audits", |t| {
                            t.string("body").null();
                            t.timestamps();
                        });
                    }),
                );
                all.add(
                    2,
                    "remove",
                    if with_default {
                        F(|s| {
                            s.remove_timestamps_with("audits", |c| {
                                c.default_sql("CURRENT_TIMESTAMP");
                            });
                        })
                    } else {
                        F(|s| s.remove_timestamps("audits"))
                    },
                )
            };
            Migrator::new(&db, all()).up().await.unwrap();
            run(&db, "INSERT INTO audits (body) VALUES ('kept')").await;
            let down = Migrator::new(&db, all()).down(1).await;
            assert_eq!(down.is_ok(), with_default, "{:?} {down:?}", db.dialect());
        }
    }
}

/// Each database keeps what the same migration did there.
#[tokio::test]
async fn two_databases_are_undone_each_in_its_own_way() {
    let all = || {
        Migrations::new().add(
            1,
            "add",
            F(|s| {
                s.add_column_if_not_exists("notes", "body", |c| {
                    c.string().null();
                });
            }),
        )
    };
    let (one, other) = (sqlite().await, sqlite().await);
    run(&one, "CREATE TABLE notes (id integer, body varchar)").await;
    run(&other, "CREATE TABLE notes (id integer)").await;
    for db in [&one, &other] {
        let before = picture(db).await;
        Migrator::new(db, all()).up().await.unwrap();
        assert_eq!(columns(db, "notes").await.len(), 2);
        Migrator::new(db, all()).down(1).await.unwrap();
        assert_eq!(picture(db).await, before);
    }
}

/// The type was there, and its drop is undone before its `create_enum`, which did nothing.
#[tokio::test]
async fn a_type_that_was_there_outlives_its_drop_and_the_rollback() {
    let Some((db, _)) = pg_database("un_type_twice").await else {
        return;
    };
    run(&db, "CREATE TYPE mood AS ENUM ('a')").await;
    let all = || {
        Migrations::new().add(
            1,
            "both",
            F(|s| {
                s.create_enum("mood", ["a"]);
                s.drop_enum_if_exists("mood", ["a"]);
            }),
        )
    };
    let before = picture(&db).await;
    Migrator::new(&db, all()).up().await.unwrap();
    assert!(db.schema().enums().await.unwrap().is_empty());
    Migrator::new(&db, all()).down(1).await.unwrap();
    assert_eq!(picture(&db).await, before);
}
