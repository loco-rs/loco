//! Names, options, comments and values written into SQL: each is quoted, limited to known values,
//! or refused with an error. PostgreSQL runs when `ORM_PG_URL` is set.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use loco_orm::constraints::{set_constraints, set_constraints_sql, ConstraintMode};
use loco_orm::exec::{ConnectOptions, ExplainOptions, SessionValue};
use loco_orm::fixtures::{insert_fixtures_set, FixtureRow};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColType, DatabaseTasks, Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagFormat, TagName};
use loco_orm::{raw, Error, Reflect};

use crate::common::{dbs, pg, pg_server_url, snapshot, two, F};

/// Names that need quoting, end a quoted name or literal early, or open a comment.
const NAMES: &[&str] = &[
    "order",
    "price-positive",
    "first name",
    "Mixed",
    "it's",
    "a\"b",
    "x\"; DROP TABLE canary; --",
    "x'); DROP TABLE canary; --",
    "x) ; DROP TABLE canary; --",
    "$$; DROP TABLE canary; --",
    "$$",
    "$loco$",
    "a/",
    "/*",
    "*/",
    "--",
    "back\\",
    "a, b",
    "x (y",
    "a VALUES b",
    "%s ? $1",
    "été",
];

/// One schema operation on a name.
type Op = fn(&mut Schema, &str);

struct Named(Op, String);
impl Change for Named {
    fn change(&self, s: &mut Schema) {
        (self.0)(s, &self.1);
    }
}

fn base(s: &mut Schema) {
    s.create_table("canary", |t| {
        t.integer("n");
    });
    s.create_table("parents", |t| {
        t.id();
        t.integer("n");
    });
    s.create_table("things", |t| {
        t.integer("n");
        t.string("title");
        t.integer("parent_id");
        t.check_constraint("things_named", "n < 1000");
    });
    s.add_index("things", "title").name("things_titled");
}

/// Runs on both databases.
const OPS: &[(&str, Op)] = &[
    ("create_table", |s, n| {
        s.create_table(n, |t| {
            t.integer("n");
        });
    }),
    ("create_table: column", |s, n| {
        s.create_table("made", |t| {
            t.integer(n);
        });
    }),
    ("create_table: check", |s, n| {
        s.create_table("made", |t| {
            t.integer("n");
            t.check_constraint(n, "n > 0");
        });
    }),
    ("create_table: default", |s, n| {
        s.create_table("made", |t| {
            t.string("a").default(n);
        });
    }),
    ("create_table: comment", |s, n| {
        s.create_table("made", |t| {
            t.string("a").comment(n);
            t.comment(n);
        });
    }),
    ("create_table: foreign key", |s, n| {
        s.create_table("made", |t| {
            t.integer("parent_id");
            t.foreign_key("parents").column("parent_id").name(n);
        });
    }),
    ("rename_table", |s, n| s.rename_table("things", n)),
    ("add_column", |s, n| {
        s.add_column("things", n, |c| {
            c.string();
        });
    }),
    ("rename_column", |s, n| {
        s.rename_column("things", "title", n)
    }),
    ("add_index", |s, n| {
        s.add_index("things", "n").name(n);
    }),
    ("rename_index", |s, n| {
        s.change_table("things", |t| t.rename_index("things_titled", n));
    }),
    ("add_check_constraint", |s, n| {
        s.add_check_constraint("things", n, "n > 0");
    }),
    ("add_foreign_key", |s, n| {
        s.add_foreign_key("things", "parents")
            .column("parent_id")
            .name(n);
    }),
    ("create_view", |s, n| {
        s.create_view(n, "SELECT n FROM things")
    }),
    ("create_table_as", |s, n| {
        s.create_table_as(n, "SELECT n FROM things");
    }),
];

/// PostgreSQL only.
const PG_OPS: &[(&str, Op)] = &[
    ("change_table_comment", |s, n| {
        s.change_table_comment("things", None, Some(n));
    }),
    ("change_column_comment", |s, n| {
        s.change_column_comment("things", "n", None, Some(n));
    }),
    ("create_enum: as a column type", |s, n| {
        s.create_enum(n, ["a"]);
        s.create_table("made", |t| {
            t.integer("n");
        });
        s.add_column("made", "kind", |c| {
            c.enum_native(n);
        });
    }),
    ("create_materialized_view", |s, n| {
        s.create_materialized_view(n, "SELECT n FROM things");
    }),
    ("create_enum: name", |s, n| s.create_enum(n, ["a", "b"])),
    ("create_enum: value", |s, n| s.create_enum("mood", ["a", n])),
    ("rename_enum", |s, n| {
        s.create_enum("mood", ["a"]);
        s.rename_enum("mood", n);
    }),
    ("rename_enum_value", |s, n| {
        s.create_enum("mood", ["a"]);
        s.rename_enum_value("mood", "a", n);
    }),
    ("create_domain", |s, n| s.create_domain(n, ColType::Integer)),
    ("create_type: name", |s, n| {
        s.create_type(n, [("a", ColType::Integer)]);
    }),
    ("create_type: field", |s, n| {
        s.create_type("pair", [(n, ColType::Integer)]);
    }),
    ("create_range_type: name", |s, n| {
        s.create_range_type(n, ColType::Double, Some("float8mi"), None);
    }),
    ("create_schema", |s, n| s.create_schema(n)),
    ("rename_schema", |s, n| {
        s.create_schema("sql_text_renamed");
        s.rename_schema("sql_text_renamed", n);
    }),
    ("add_unique_constraint", |s, n| {
        s.add_unique_constraint("things", "n").name(n);
    }),
    ("change_table: unique", |s, n| {
        s.change_table("things", |t| {
            t.unique_constraint("n").name(n);
        });
    }),
    ("add_exclusion_constraint", |s, n| {
        s.add_exclusion_constraint("things", "n WITH =")
            .using("btree")
            .name(n);
    }),
];

/// Names something that is not there: nothing happens, or the server says it does not know the
/// whole of the name. PostgreSQL only, but for the first ones.
const ABSENT: &[(&str, Op)] = &[
    ("drop_table_if_exists", |s, n| s.drop_table_if_exists(n)),
    ("remove_column_if_exists", |s, n| {
        s.remove_column_if_exists("things", n);
    }),
    ("drop_schema_if_exists", |s, n| s.drop_schema_if_exists(n)),
    ("remove_check_constraint_if_exists", |s, n| {
        s.remove_check_constraint_if_exists("things", n, "n > 0");
    }),
    ("validate_constraint", |s, n| {
        s.validate_constraint("things", n)
    }),
    ("validate_check_constraint", |s, n| {
        s.validate_check_constraint("things", n);
    }),
    ("add_enum_value", |s, n| s.add_enum_value(n, n)),
    ("add_unique_constraint_using_index", |s, n| {
        s.add_unique_constraint_using_index("things", n).name(n);
    }),
    ("enable_extension", |s, n| s.enable_extension(n)),
];

/// Text that must be a known word: anything else is an error before the database sees it.
const WORDS: &[(&str, Op)] = &[
    ("index using", |s, n| {
        s.add_index("things", "n").name("i").using(n);
    }),
    ("index opclass", |s, n| {
        s.add_index("things", "title").name("i").opclass("title", n);
    }),
    ("index order", |s, n| {
        s.add_index("things", "title").name("i").order("title", n);
    }),
    ("index order_all", |s, n| {
        s.add_index("things", "title").name("i").order_all(n);
    }),
    ("exclusion using", |s, n| {
        s.add_exclusion_constraint("things", "n WITH =")
            .using(n)
            .name("e");
    }),
    ("range subtype_diff", |s, n| {
        s.create_range_type("r", ColType::Double, Some(n), None);
    }),
];

async fn canary_lives(db: &Db) -> bool {
    raw::query::<(i64,)>("SELECT COUNT(*) FROM canary")
        .one()
        .on(db)
        .await
        .is_ok_and(|(n,)| n == 1)
}

/// Every schema operation with every name: it works and can be undone, or it is refused before
/// a statement is sent. The database never sees a statement it cannot parse.
#[tokio::test]
async fn schema_operations_take_any_name() {
    let mut wrong = String::new();
    for db in dbs("sql_text_schema").await {
        let postgres = db.dialect() == Dialect::Postgres;
        let ops = OPS.iter().chain(if postgres { PG_OPS } else { &[] });
        Migrator::new(&db, two(F(base), F(|_| {})))
            .up_to(1)
            .await
            .unwrap();
        raw::execute("INSERT INTO canary (n) VALUES (1)")
            .run()
            .on(&db)
            .await
            .unwrap();
        let before = snapshot(&db).await;
        for (what, op) in ops {
            for name in NAMES {
                let migrator = Migrator::new(&db, two(F(base), Named(*op, (*name).to_owned())));
                let up = migrator.up().await.map(drop);
                let result = match up {
                    Ok(()) => migrator.down(1).await.map(drop),
                    refused @ Err(Error::Configuration(_) | Error::Unsupported { .. }) => {
                        // A `"` in a name is refused while the migration is recorded.
                        assert!(name.contains('"'), "{what} {name}: {refused:?}");
                        Ok(())
                    }
                    Err(e) => Err(e),
                };
                if let Err(e) = result {
                    let _ = writeln!(wrong, "{:?} {what} `{name}`: {e}", db.dialect());
                    break;
                }
                assert!(canary_lives(&db).await, "{what} `{name}`");
            }
            assert_eq!(snapshot(&db).await, before, "{what}\n{wrong}");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// The operations on something that exists already, given a name that does not.
#[tokio::test]
async fn schema_operations_on_an_absent_name() {
    let mut wrong = String::new();
    for db in dbs("sql_text_absent").await {
        let postgres = db.dialect() == Dialect::Postgres;
        let ops = if postgres { ABSENT } else { &ABSENT[..2] };
        Migrator::new(&db, two(F(base), F(|_| {})))
            .up_to(1)
            .await
            .unwrap();
        raw::execute("INSERT INTO canary (n) VALUES (1)")
            .run()
            .on(&db)
            .await
            .unwrap();
        let before = snapshot(&db).await;
        for (what, op) in ops {
            for name in NAMES {
                let up = Migrator::new(&db, two(F(base), Named(*op, (*name).to_owned())))
                    .up()
                    .await;
                match up {
                    Ok(_) => {
                        raw::execute("DELETE FROM schema_migrations WHERE version = 2")
                            .run()
                            .on(&db)
                            .await
                            .unwrap();
                    }
                    Err(Error::Configuration(_) | Error::Unsupported { .. }) => {}
                    // Class 42 but not a syntax error, or no such extension: the name was read.
                    Err(Error::Database(e))
                        if e.code.as_deref().is_some_and(|c| {
                            matches!(c, "42704" | "42P01" | "0A000" | "58P01" | "22023")
                        }) => {}
                    Err(e) => {
                        let _ = writeln!(wrong, "{:?} {what} `{name}`: {e:?}", db.dialect());
                    }
                }
                assert!(canary_lives(&db).await, "{what} `{name}`");
            }
            assert_eq!(snapshot(&db).await, before, "{what}");
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// A virtual table's name is quoted; its module and arguments are raw SQL.
#[tokio::test]
async fn virtual_table_names() {
    let db = &dbs("sql_text_virtual").await[0];
    let create: Op = |s, n| s.create_virtual_table(n, "fts5", ["title"]);
    for name in NAMES {
        let migrator = Migrator::new(db, two(F(base), Named(create, (*name).to_owned())));
        match migrator.up().await {
            Ok(_) => {
                migrator
                    .down(2)
                    .await
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
            }
            Err(Error::Configuration(_)) if name.contains('"') => {
                migrator.down(1).await.unwrap();
            }
            Err(e) => panic!("{name}: {e}"),
        }
    }
}

/// A word of the grammar is one of its words, or an error that names it.
#[tokio::test]
async fn schema_words_are_checked() {
    let Some(db) = pg("sql_text_words").await else {
        return;
    };
    Migrator::new(&db, two(F(base), F(|_| {})))
        .up_to(1)
        .await
        .unwrap();
    for (what, op) in WORDS {
        for word in NAMES
            .iter()
            .filter(|n| !matches!(**n, "order" | "Mixed" | "été"))
        {
            let error = Migrator::new(&db, two(F(base), Named(*op, (*word).to_owned())))
                .up()
                .await
                .unwrap_err();
            assert!(
                matches!(&error, Error::Configuration(m) if m.contains(word)),
                "{what} `{word}`: {error:?}"
            );
        }
    }
    // The words the database has still work.
    Migrator::new(
        &db,
        two(
            F(base),
            F(|s| {
                s.add_index("things", "title")
                    .name("i1")
                    .using("btree")
                    .opclass("title", "text_pattern_ops");
                s.add_index("things", "title")
                    .name("i2")
                    .order("title", "DESC NULLS LAST");
                s.add_index("things", "title")
                    .name("i3")
                    .opclass("title", "pg_catalog.text_ops");
                s.create_range_type("r", ColType::Double, Some("pg_catalog.float8mi"), None);
            }),
        ),
    )
    .up()
    .await
    .unwrap();
}

/// `ATTACH`ed SQLite schemas: the schema goes on the index, not on the table.
#[tokio::test]
async fn sqlite_index_on_a_table_of_another_schema() {
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").max_connections(1))
        .await
        .unwrap();
    raw::execute("ATTACH ':memory:' AS other")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE other.things (n integer)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let index = F(|s| {
        s.add_index("other.things", "n").name("things_n");
    });
    Migrator::new(&db, Migrations::new().add(1, "index", index))
        .up()
        .await
        .unwrap();
    let sql: (String,) = raw::query("SELECT sql FROM other.sqlite_master WHERE name = 'things_n'")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(sql.0, r#"CREATE INDEX "things_n" ON "things" ("n")"#);
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Fixtures, truncation and the catalog reads, on a table and a column with every name.
#[tokio::test]
async fn data_calls_take_any_name() {
    for db in dbs("sql_text_data").await {
        let postgres = db.dialect() == Dialect::Postgres;
        raw::execute("CREATE TABLE canary (n integer)")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute("INSERT INTO canary (n) VALUES (1)")
            .run()
            .on(&db)
            .await
            .unwrap();
        for name in NAMES {
            let q = quoted(name);
            let key = if postgres { "bigserial" } else { "integer" };
            raw::execute(&format!("CREATE TABLE {q} ({q} {key} PRIMARY KEY, t text)"))
                .run()
                .on(&db)
                .await
                .unwrap();
            let count = async || {
                raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {q}"))
                    .one()
                    .on(&db)
                    .await
                    .unwrap()
                    .0
            };
            let row: FixtureRow = [
                ((*name).to_owned(), serde_json::json!(7)),
                ("t".to_owned(), serde_json::json!(name)),
            ]
            .into_iter()
            .collect();
            // Twice: the second call deletes what the first wrote.
            for _ in 0..2 {
                insert_fixtures_set(&db, &[(*name, vec![row.clone()])], &[*name])
                    .await
                    .unwrap_or_else(|e| panic!("{name}: {e}"));
            }
            let stored: Vec<(String,)> = raw::query(&format!("SELECT t FROM {q}"))
                .all()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(stored, vec![((*name).to_owned(),)]);

            // A dot is no part of these names, so the catalog calls take them as they are.
            let reflect = db.schema();
            let table = if name.contains('"') {
                q.as_str()
            } else {
                *name
            };
            let columns = reflect.columns(table).await.unwrap();
            assert_eq!(columns.len(), 2, "{name}");
            assert_eq!(columns[0].name, *name);
            assert_eq!(reflect.primary_key(name).await.unwrap(), [*name]);
            assert!(reflect.indexes(table).await.unwrap().is_empty());
            assert!(reflect.foreign_keys(table).await.unwrap().is_empty());
            assert!(reflect.check_constraints(table).await.unwrap().is_empty());
            assert!(!reflect.index_name_exists(table, name).await.unwrap());
            if postgres {
                reflect.reset_pk_sequence(table).await.unwrap();
                raw::execute(&format!("INSERT INTO {q} (t) VALUES ('next')"))
                    .run()
                    .on(&db)
                    .await
                    .unwrap_or_else(|e| panic!("{name}: the sequence was not moved: {e}"));
                assert_eq!(count().await, 2);
            }
            DatabaseTasks::truncate(&db, name).await.unwrap();
            assert_eq!(count().await, 0, "{name}");
            DatabaseTasks::truncate_tables(&db, &[*name, *name])
                .await
                .unwrap();
            assert!(canary_lives(&db).await, "{name}");
            raw::execute(&format!("DROP TABLE {q}"))
                .run()
                .on(&db)
                .await
                .unwrap();
        }
    }
}

#[model(table_name = "sql_text_posts")]
pub struct Post {
    #[primary_key]
    pub id: Id<Self>,
    pub title: String,
}

async fn posts(db: &Db) {
    raw::execute("CREATE TABLE sql_text_posts (id bigint PRIMARY KEY, title text NOT NULL)")
        .run()
        .on(db)
        .await
        .unwrap();
    for (id, title) in [(1, "a"), (2, "b"), (3, "c")] {
        raw::execute("INSERT INTO sql_text_posts (id, title) VALUES ($1, $2)")
            .bind(id)
            .bind(title)
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

/// The query calls that take a string: a column name, an `EXPLAIN` option, a comment, a log tag.
#[tokio::test]
async fn query_calls_take_any_text() {
    for db in dbs("sql_text_query").await {
        let postgres = db.dialect() == Dialect::Postgres;
        posts(&db).await;
        for text in NAMES {
            // Not a column of the table, and never anything else.
            let read = Post::query()
                .order(loco_orm::sql::unqualified_column::<i64>(text).asc())
                .all()
                .on(&db)
                .await;
            match read {
                // SQLite reads an unknown quoted name as text.
                Ok(rows) => assert!(!postgres && rows.len() == 3, "{text}"),
                Err(e) => assert!(e.to_string().contains("no") || postgres, "{text}: {e}"),
            }

            let plan = Post::query()
                .explain_with(&ExplainOptions::new().word(text))
                .on(&db)
                .await;
            if postgres {
                assert!(
                    matches!(plan, Err(Error::Configuration(_))),
                    "{text}: {plan:?}"
                );
            } else {
                // SQLite has no options and ignores them.
                plan.unwrap();
            }

            let sql = raw::select_text()
                .project("id")
                .from_sql("sql_text_posts")
                .comment(text)
                .to_sql();
            let rows: Vec<(i64,)> = raw::query(&sql)
                .all()
                .on(&db)
                .await
                .unwrap_or_else(|e| panic!("comment `{text}`: {e}"));
            assert_eq!(rows.len(), 3, "comment `{text}`");

            for format in [TagFormat::Legacy, TagFormat::SqlCommenter] {
                let logs = QueryLogs::new()
                    .format(format)
                    .tag(Tag::fixed(TagName::new("path"), *text));
                let comment = logs.comment(&QueryContext::new()).unwrap();
                let (one,): (i64,) = raw::query(&format!("SELECT CAST(1 AS bigint) {comment}"))
                    .one()
                    .on(&db)
                    .await
                    .unwrap_or_else(|e| panic!("tag `{text}` in {comment}: {e}"));
                assert_eq!(one, 1);
            }
        }
    }
}

/// A path that ends in `/` closes its comment, and an ordinary tag is written as before.
#[test]
fn a_tag_that_ends_in_a_slash_closes_its_comment() {
    let comment = |value: &str| {
        QueryLogs::new()
            .format(TagFormat::Legacy)
            .tag(Tag::fixed(TagName::new("path"), value))
            .comment(&QueryContext::new())
            .unwrap()
    };
    assert_eq!(comment("/posts/"), "/*path:/posts/ */");
    assert_eq!(comment("/posts"), "/*path:/posts*/");
}

/// The options PostgreSQL knows go through as written.
#[tokio::test]
async fn known_explain_options_work() {
    let Some(db) = pg("sql_text_explain").await else {
        return;
    };
    posts(&db).await;
    for word in [
        "analyze",
        "VERBOSE",
        "costs off",
        "format json",
        "Buffers",
        "summary true",
    ] {
        Post::query()
            .explain_with(&ExplainOptions::new().word(word))
            .on(&db)
            .await
            .unwrap_or_else(|e| panic!("{word}: {e}"));
    }
}

/// An ordinary column name is written bare, any other is quoted.
#[test]
fn unqualified_column_is_a_name() {
    let sql = |name: &str| {
        Post::query()
            .order(loco_orm::sql::unqualified_column::<i64>(name).asc())
            .to_sql_inline(Dialect::Postgres)
            .unwrap()
    };
    assert!(
        sql("title").ends_with("ORDER BY title ASC"),
        "{}",
        sql("title")
    );
    assert!(sql("order").ends_with("ORDER BY \"order\" ASC"));
    assert!(sql("a\"b").ends_with("ORDER BY \"a\"\"b\" ASC"));
}

/// Constraint names, session variables, the session role and the database name.
#[tokio::test]
async fn session_calls_take_any_text() {
    assert_eq!(
        set_constraints_sql(ConstraintMode::Deferred, &["a\"b", "c"]),
        "SET CONSTRAINTS \"a\"\"b\", \"c\" DEFERRED"
    );
    let Some(db) = pg("sql_text_session").await else {
        return;
    };
    let url = pg_server_url().unwrap();
    for text in NAMES {
        // No such constraint or role: the server says so by name, having read the whole of it.
        for (result, code) in [
            (
                set_constraints(&db, ConstraintMode::Deferred, &[*text]).await,
                "42704",
            ),
            (
                db.acquire()
                    .await
                    .unwrap()
                    .set_session_auth(Some(text))
                    .await,
                "22023",
            ),
        ] {
            let error = result.unwrap_err();
            assert!(
                matches!(&error, Error::Database(e) if e.code.as_deref() == Some(code)),
                "{text}: {error:?}"
            );
        }
        let session = Db::connect_with(
            ConnectOptions::new(&url)
                .max_connections(1)
                .session_variable("application_name", SessionValue::text(*text)),
        )
        .await
        .unwrap();
        let (name,): (String,) = raw::query("SHOW application_name")
            .one()
            .on(&session)
            .await
            .unwrap();
        if text.is_ascii() {
            assert_eq!(name, *text);
        }
        session.close().await;
        assert!(
            Db::connect_with(ConnectOptions::new(&url).session_variable(*text, SessionValue::On))
                .await
                .is_err()
                || matches!(*text, "order" | "Mixed"),
            "{text}"
        );
    }
    // One database, whose name holds every character that matters.
    let odd = "sql_text \"; -- '$$/*";
    let encoded = "sql_text%20%22%3B%20--%20%27%24%24%2F%2A";
    let (head, _) = url.rsplit_once('/').unwrap();
    let odd_url = format!("{head}/{encoded}");
    let _ = Db::drop_database(&odd_url).await;
    assert!(Db::create_database(&odd_url, None).await.unwrap());
    let there: Vec<(String,)> =
        raw::query("SELECT datname::text FROM pg_database WHERE datname = $1")
            .bind(odd)
            .all()
            .on(&db)
            .await
            .unwrap();
    let dropped = Db::drop_database(&odd_url).await;
    assert_eq!(there.len(), 1);
    assert!(dropped.unwrap());
}

/// A NUL character in the text of a statement is an error at once, on both databases, wherever
/// the text came from. SQLite's driver used to prepare the rest of it for ever.
#[tokio::test]
async fn nul_in_a_statement_is_an_error() {
    for db in dbs("sql_text_nul").await {
        posts(&db).await;
        for sql in ["SELECT 1\0", "\0", "SELECT 1; \0SELECT 2", "SELECT '\0'"] {
            let run = async {
                let read = raw::query::<(i64,)>(sql).all().on(&db).await.map(drop);
                let written = raw::execute(sql).run().on(&db).await.map(drop);
                let inside = db
                    .transaction(async |tx| raw::execute(sql).run().on(tx).await.map(drop))
                    .await;
                [read, written, inside]
            };
            let results = tokio::time::timeout(Duration::from_secs(10), run)
                .await
                .unwrap_or_else(|_| panic!("{:?} hangs on {sql:?}", db.dialect()));
            for result in results {
                assert!(result.is_err(), "{:?} {sql:?}", db.dialect());
            }
        }
        // Through the calls that write a name, and the connection still works.
        let named = tokio::time::timeout(Duration::from_secs(10), async {
            [
                insert_fixtures_set(&db, &[], &["a\0b"]).await,
                DatabaseTasks::truncate(&db, "a\0b").await,
            ]
        })
        .await
        .expect("a call hangs on a NUL in a name");
        assert!(named.iter().all(Result::is_err));
        assert_eq!(Post::query().count().on(&db).await.unwrap(), 3);
    }
}

/// Statements SQLite cannot prepare, of every shape that leaves the driver with text to go on.
#[tokio::test]
async fn a_statement_that_does_not_prepare_is_an_error() {
    let db = crate::common::sqlite().await;
    for sql in [
        "SELECT",
        "SELEC 1",
        "SELECT 1; SELEC 2",
        "'",
        "\"",
        "/*",
        "/* a",
        "`",
        "[",
        "SELECT 1; '",
        "x'0",
        "SELECT 1; /*",
        "(",
        ";;(",
        "\u{1}",
        "SELECT \u{feff}",
        "\\",
    ] {
        let run = raw::execute(sql).run().on(&db);
        // An open comment is an empty statement to SQLite: it may be Ok, it may not hang.
        let _ = tokio::time::timeout(Duration::from_secs(10), run)
            .await
            .unwrap_or_else(|_| panic!("hangs on {sql:?}"));
    }
    let (one,): (i64,) = raw::query("SELECT 1").one().on(&db).await.unwrap();
    assert_eq!(one, 1);
}

/// A NUL in a value: SQLite stores it, PostgreSQL cannot; a write names the column, a lookup says
/// the text is invalid.
#[tokio::test]
async fn nul_in_a_value_is_invalid_text() {
    for db in dbs("sql_text_nul_value").await {
        posts(&db).await;
        let made = Post::new()
            .set(Post::id, Id::new(9))
            .set(Post::title, "a\0b")
            .create()
            .on(&db)
            .await;
        let found = Post::filter(Post::title.eq("a\0b")).first().on(&db).await;
        if db.dialect() == Dialect::Postgres {
            assert!(
                matches!(&made, Err(Error::UnstorableValue { column: Some(c), .. }) if c == "title"),
                "{made:?}"
            );
            assert!(matches!(found, Err(Error::InvalidText { .. })), "{found:?}");
        } else {
            assert_eq!(made.unwrap().title, "a\0b");
            assert_eq!(found.unwrap().unwrap().id, Id::new(9));
        }
    }
}

/// A page past the last one is empty and keeps the total, however large its number.
#[tokio::test]
async fn a_page_past_the_end_is_empty() {
    const MAX: u64 = i64::MAX as u64;
    for db in dbs("sql_text_pages").await {
        posts(&db).await;
        for (page, size) in [
            (3, 2),
            (MAX, 1),
            (MAX, 2),
            (MAX, MAX),
            (u64::MAX, 1),
            (u64::MAX, u64::MAX),
            (2, u64::MAX),
        ] {
            let got = Post::query()
                .paginate(page, size)
                .on(&db)
                .await
                .unwrap_or_else(|e| panic!("page {page} of {size}: {e}"));
            assert!(got.items.is_empty(), "page {page} of {size}");
            assert_eq!(got.total_items, 3);
        }
        let whole = Post::query().paginate(1, u64::MAX).on(&db).await.unwrap();
        assert_eq!((whole.items.len(), whole.total_pages), (3, 1));
        assert_eq!(
            Post::query()
                .paginate(2, 2)
                .on(&db)
                .await
                .unwrap()
                .items
                .len(),
            1
        );
    }
}

// ---- the source ---------------------------------------------------------------------------

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Fails unless `find` finds in every source file exactly the lines `allowed` counts for it.
fn check_sources(allowed: &[(&str, usize, &str)], find: fn(&str) -> Vec<(usize, &str)>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    files.sort();
    let mut wrong = String::new();
    for file in files {
        let name = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if name == "render/quote.rs" || name.ends_with("tests.rs") {
            continue;
        }
        let source = std::fs::read_to_string(&file).unwrap();
        let found = find(&source);
        let expected = allowed
            .iter()
            .find(|(f, ..)| *f == name)
            .map_or(0, |(_, n, _)| *n);
        if found.len() != expected {
            let _ = writeln!(wrong, "{name}: {} found, {expected} allowed", found.len());
            for (n, line) in found {
                let _ = writeln!(wrong, "    {n}: {line}");
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "use a helper of render/quote.rs:\n{wrong}"
    );
}

/// The lines of `source` that quote SQL text by hand: a placeholder inside quotes or a comment in
/// a string with SQL in it, a string that is only a quoted placeholder, a doubled quote, and a
/// fixed `$$`.
fn quoted_by_hand(source: &str) -> Vec<(usize, &str)> {
    const SQL: &[&str] = &[
        "SELECT ",
        "INSERT ",
        "UPDATE ",
        "DELETE ",
        "CREATE ",
        "ALTER ",
        "DROP ",
        "FROM ",
        "WHERE ",
        "PRAGMA ",
        "TABLE ",
        "SET ",
        "AND ",
        "VALUES",
        "RETURNING ",
        "COMMENT ",
        "CONSTRAINT ",
        "TRUNCATE ",
        "EXPLAIN ",
        "ORDER BY",
    ];
    // Test modules sit at the end of a file.
    let code = source
        .find("#[cfg(test)]\nmod ")
        .map_or(source, |at| &source[..at]);
    code.lines()
        .enumerate()
        .filter(|(_, line)| {
            let line = line.trim();
            if line.starts_with("//") {
                return false;
            }
            let doubled = line.contains(r#", "''")"#) || line.contains(r#", "\"\"")"#);
            let only_quotes = line.contains(r#""\"{}\"""#) || line.contains(r#""'{}'""#);
            let placeholder = line.contains(r#"\"{"#)
                || line.contains("'{")
                || line.contains("/*{")
                || line.contains("/* {");
            let sql = SQL.iter().any(|word| line.contains(word));
            (doubled && line.contains("replace("))
                || only_quotes
                || (placeholder && sql)
                || line.contains("$$")
        })
        .map(|(n, line)| (n + 1, line.trim()))
        .collect()
}

/// The lines of `source` that put a placeholder where SQL has a name (`FROM {`, `TO {`), when
/// nothing shows that it was quoted: neither its statement nor the `let` that made it calls one
/// of the helpers. A wrong hit is cheaper than a miss.
fn unquoted_names(source: &str) -> Vec<(usize, &str)> {
    let place = regex::Regex::new(
        r"\b(?:TABLE|FROM|INTO|UPDATE|JOIN|ON|CONSTRAINT|COLUMN|INDEX|SCHEMA|TYPE|VIEW|DATABASE|EXISTS|TO|USING|DOMAIN|EXTENSION|SEQUENCE|SET|BY|RETURNING|TRUNCATE|COLLATE|AUTHORIZATION|ONLY|VALUE|AS|REFERENCES|TRIGGER) \{(\w*)[:}]",
    )
    .unwrap();
    let helper = r"\b(?:quote_table|quote_table_name|quote|ident|ident_list|table|text|text_literal|qualified|quote::\w+)\b";
    let quoted = regex::Regex::new(helper).unwrap();
    let starts =
        regex::Regex::new(r"^\s{0,4}(?:pub(?:\(\w+\))? )?(?:const )?(?:async )?fn ").unwrap();
    let code = source
        .find("#[cfg(test)]\nmod ")
        .map_or(source, |at| &source[..at]);
    let lines: Vec<&str> = code.lines().collect();
    let mut out = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        if line.trim().starts_with("//") {
            continue;
        }
        let end = (n..lines.len().min(n + 14))
            .find(|i| lines[*i].trim_end().ends_with(';'))
            .map_or(lines.len().min(n + 14), |i| i + 1);
        let start = (0..=n)
            .rev()
            .find(|i| starts.is_match(lines[*i]))
            .unwrap_or(0);
        let statement = lines[n..end].join("\n");
        let before = lines[start..=n].join("\n");
        let bad = place.captures_iter(line).any(|found| {
            let name = &found[1];
            if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
                return !quoted.is_match(&statement);
            }
            let made = format!(r"let (?:mut )?\(?[^;=]*\b{name}\b[^;]*{helper}");
            !regex::Regex::new(&made).unwrap().is_match(&before)
        });
        if bad {
            out.push((n + 1, line.trim()));
        }
    }
    out
}

/// Every name in a statement was quoted, or is on this list with the reason it is not.
#[test]
fn names_in_sql_text_are_quoted() {
    const REVIEWED: &[(&str, usize, &str)] = &[
        (
            "driver/postgres.rs",
            1,
            "a session variable, its name checked at connect",
        ),
        ("exec.rs", 1, "the same variable, set again after a reset"),
        (
            "fixtures.rs",
            2,
            "table names the server quoted itself (`regclass`)",
        ),
        (
            "fixtures/folder.rs",
            1,
            "a column's type, which the server quoted itself (`format_type`)",
        ),
        (
            "integrity.rs",
            1,
            "quoted in the named arguments below the text",
        ),
        (
            "migrate/dump_objects.rs",
            2,
            "a sequence option, and a sequence name the server quoted",
        ),
        (
            "migrate/reflect.rs",
            1,
            "a view name as its own statement writes it",
        ),
        ("migrate/runner.rs", 1, "names the query quoted"),
        (
            "migrate/schema.rs",
            2,
            "the SELECT of a view, raw by design",
        ),
        ("migrate/tasks.rs", 1, "a list of names, each quoted above"),
        ("query/compose.rs", 1, "a fixed word: MATERIALIZED"),
        ("raw.rs", 2, "`order_sql`, raw by design"),
        (
            "render/ddl.rs",
            11,
            "types, fixed words, raw SQL by design, and names quoted by a helper of the file",
        ),
        ("render/sql.rs", 2, "a type, in a test"),
    ];
    check_sources(REVIEWED, unquoted_names);
}

/// Quotes, comments and dollar quotes are written by `render/quote.rs` alone. A line this test
/// finds should call one of its helpers; one that writes no SQL goes in the list with its reason.
#[test]
fn sql_text_is_quoted_in_one_place() {
    const NOT_SQL: &[(&str, usize, &str)] = &[
        ("exec/log.rs", 2, "the text of a log line"),
        ("exec/tx_options.rs", 2, "a number of milliseconds"),
        ("inspect.rs", 3, "the text `inspect` answers"),
        ("msgpack/wire.rs", 1, "a YAML string"),
        (
            "pg_value.rs",
            2,
            "the text of a tsvector or tsquery, sent as a bound value",
        ),
        (
            "raw/quoting.rs",
            2,
            "one escaped by the function it calls, and a time",
        ),
        ("render/ddl.rs", 2, "a date in a JSON array"),
        (
            "render/sql.rs",
            5,
            "a date, and dates and times in an array value",
        ),
    ];
    check_sources(NOT_SQL, quoted_by_hand);
}

#[test]
fn the_source_check_sees_what_it_should() {
    for line in [
        r#"format!("DELETE FROM \"{table}\"")"#,
        r#"format!("AND name = '{}'", x)"#,
        r#"format!("\"{}\"", x)"#,
        r#"t.replace('\'', "''")"#,
        r#"format!("DO $$ BEGIN {x} END $$")"#,
        r#"format!("SELECT /* {note} */ 1")"#,
    ] {
        assert_eq!(quoted_by_hand(line).len(), 1, "{line}");
    }
    for line in [
        r#"format!("no table named '{name}'")"#,
        r#"// "DELETE FROM \"{t}\"""#,
    ] {
        assert!(quoted_by_hand(line).is_empty(), "{line}");
    }
    for (code, hits) in [
        (r#"let sql = format!("DROP TABLE {name}");"#, 1),
        (r#"let sql = format!("DROP TABLE {}", name);"#, 1),
        (
            r#"let sql = format!("DROP TABLE {}", quote::table(name));"#,
            0,
        ),
        (
            "let name = ident(name);\nlet sql = format!(\"DROP VIEW {name}\");",
            0,
        ),
    ] {
        assert_eq!(unquoted_names(code).len(), hits, "{code}");
    }
}
