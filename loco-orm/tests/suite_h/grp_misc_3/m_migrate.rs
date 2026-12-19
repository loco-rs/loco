//! Unit M (D74.3, D76): recorded operations with their arguments, `change_table`'s
//! `change` / `change_default` / `change_null`, `references(..).foreign_key(false)`,
//! index `desc` / `length`, and `Migrator::current_version`. SQLite always, Postgres
//! with `ORM_PG_URL`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use common::{dbs, round_trip, snapshot, two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColumnType, Migrator, RecordedOp};
use loco_orm::{raw, Db, Error, Value};

fn recorded(f: impl FnOnce(&mut Schema)) -> Vec<RecordedOp> {
    let mut s = Schema::new();
    f(&mut s);
    s.recorded()
}

// ---------------------------------------------------------------------------
// 1. Recorded operations expose their arguments (Rails command_recorder_test)

#[test]
fn invert_rename_table_swaps_the_names() {
    let ops = recorded(|s| s.revert(|s| s.rename_table("old", "new")));
    assert_eq!(
        ops,
        [RecordedOp::RenameTable {
            from: "new".to_owned(),
            to: "old".to_owned(),
        }]
    );
}

#[test]
fn invert_add_index_is_remove_index_with_its_columns() {
    let ops = recorded(|s| {
        s.revert(|s| {
            s.add_index("table", ["one", "two"]);
        });
    });
    let [RecordedOp::RemoveIndex(index)] = ops.as_slice() else {
        panic!("{ops:?}");
    };
    assert_eq!(index.table, "table");
    assert_eq!(index.columns, ["one", "two"]);
    assert_eq!(index.name, "index_table_on_one_and_two");
}

#[test]
fn invert_change_table_records_the_removed_columns_type() {
    let ops = recorded(|s| {
        s.revert(|s| {
            s.change_table("fruits", |t| {
                t.string("name");
                t.rename("kind", "cultivar");
            });
        });
    });
    assert_eq!(ops.len(), 2, "{ops:?}");
    assert_eq!(
        ops[0],
        RecordedOp::RenameColumn {
            table: "fruits".to_owned(),
            from: "cultivar".to_owned(),
            to: "kind".to_owned(),
        }
    );
    let RecordedOp::RemoveColumn {
        table,
        name,
        column: Some(column),
        ..
    } = &ops[1]
    else {
        panic!("{:?}", ops[1]);
    };
    assert_eq!((table.as_str(), name.as_str()), ("fruits", "name"));
    assert_eq!(column.ty, ColumnType::Varchar(None));

    // `t.remove` has no type: its inverse is irreversible.
    let ops = recorded(|s| {
        s.revert(|s| s.change_table("fruits", |t| t.remove("kind")));
    });
    assert!(ops[0].is_irreversible(), "{ops:?}");
    assert_eq!(ops[0].verb(), "remove_column");
    let RecordedOp::Irreversible(inner) = &ops[0] else {
        panic!("{ops:?}");
    };
    assert!(matches!(
        **inner,
        RecordedOp::RemoveColumn { column: None, .. }
    ));
}

#[test]
fn descriptions_are_unchanged() {
    let mut s = Schema::new();
    s.revert(|s| {
        s.rename_table("old", "new");
        s.add_index("posts", ["a", "b"]);
    });
    assert_eq!(
        s.operations(),
        [
            "remove_index posts.index_posts_on_a_and_b",
            "rename_table old"
        ]
    );
    assert_eq!(
        s.recorded()
            .iter()
            .map(RecordedOp::verb)
            .collect::<Vec<_>>(),
        ["remove_index", "rename_table"]
    );
}

#[test]
fn every_inverse_carries_arguments() {
    let ops = recorded(|s| {
        s.revert(|s| {
            s.create_table("t", |t| {
                t.id();
                t.integer("n").default(3);
            });
            s.add_column("t", "x", |c| {
                c.text().null();
            });
            s.change_column("t", "n", |c| {
                c.bigint();
            })
            .from(|c| {
                c.integer();
            });
            s.change_column_null("t", "x", true)
                .backfill("none".to_owned());
            s.change_column_default("t", "n", 3, 4);
            s.add_check_constraint("t", "pos", "n > 0");
            s.create_enum("mood", ["a", "b"]);
            s.create_view("v", "SELECT 1");
            s.execute_with_down("UP", "DOWN");
            s.add_reference("t", "user_id", "users").foreign_key(false);
        });
    });
    assert_eq!(ops.len(), 10, "{ops:?}");
    let RecordedOp::RemoveReference(reference) = &ops[0] else {
        panic!("{:?}", ops[0]);
    };
    assert_eq!(reference.ref_table, "users");
    assert!(reference.foreign_key.is_none());
    assert!(reference.index.is_some());
    assert_eq!(
        ops[1],
        RecordedOp::Execute {
            sql: "DOWN".to_owned(),
            down: Some("UP".to_owned()),
        }
    );
    assert!(
        matches!(&ops[2], RecordedOp::DropView { name, sql } if name == "v" && sql == "SELECT 1")
    );
    assert!(matches!(&ops[3], RecordedOp::DropEnum { values, .. } if values == &["a", "b"]));
    assert!(
        matches!(&ops[4], RecordedOp::RemoveCheck { name, sql, .. } if name == "pos" && sql == "n > 0")
    );
    assert_eq!(
        ops[5],
        RecordedOp::ChangeDefault {
            table: "t".to_owned(),
            column: "n".to_owned(),
            from: Some(4.into()),
            to: 3.into(),
        }
    );
    // Reverting `change_null(.., true).backfill(v)` makes the column NOT NULL again,
    // filling NULLs with `v` first (Rails' `change_column_null` default).
    assert_eq!(
        ops[6],
        RecordedOp::ChangeNull {
            table: "t".to_owned(),
            column: "x".to_owned(),
            null: false,
            backfill: Some(Value::Text("none".to_owned())),
        }
    );
    let RecordedOp::ChangeColumn {
        column,
        from: Some(from),
        ..
    } = &ops[7]
    else {
        panic!("{:?}", ops[7]);
    };
    assert_eq!(column.ty, ColumnType::Integer);
    assert_eq!(from.ty, ColumnType::BigInteger);
    let RecordedOp::RemoveColumn {
        column: Some(column),
        ..
    } = &ops[8]
    else {
        panic!("{:?}", ops[8]);
    };
    assert_eq!((column.ty.clone(), column.null), (ColumnType::Text, true));
    let RecordedOp::DropTable {
        name,
        definition: Some(table),
        ..
    } = &ops[9]
    else {
        panic!("{:?}", ops[9]);
    };
    assert_eq!(name, "t");
    assert_eq!(table.column("n").unwrap().default, DefaultValue::from(3));
}

#[test]
fn migrations_list_recorded_operations_per_direction() {
    let all = Migrations::new().add(1, "rename", F(|s| s.rename_table("a", "b")));
    assert_eq!(
        all.recorded(1, Direction::Down).unwrap(),
        [RecordedOp::RenameTable {
            from: "b".to_owned(),
            to: "a".to_owned(),
        }]
    );
}

// ---------------------------------------------------------------------------
// 2. change_table: change, change_default, change_null

#[test]
fn change_table_records_change_ops() {
    let ops = recorded(|s| {
        s.change_table("delete_me", |t| {
            t.change("bar", |c| {
                c.string().null();
            });
            t.change_default("bar", DefaultValue::none(), "x");
            t.change_null("bar", true);
        });
    });
    let RecordedOp::ChangeColumn {
        table,
        column,
        from: None,
    } = &ops[0]
    else {
        panic!("{:?}", ops[0]);
    };
    assert_eq!(table, "delete_me");
    assert_eq!((column.name.as_str(), column.null), ("bar", true));
    assert_eq!(column.ty, ColumnType::Varchar(None));
    assert_eq!(
        ops[1],
        RecordedOp::ChangeDefault {
            table: "delete_me".to_owned(),
            column: "bar".to_owned(),
            from: Some(DefaultValue::none()),
            to: "x".into(),
        }
    );
    assert_eq!(
        ops[2],
        RecordedOp::ChangeNull {
            table: "delete_me".to_owned(),
            column: "bar".to_owned(),
            null: true,
            backfill: None,
        }
    );
}

#[test]
fn change_table_change_without_from_is_irreversible() {
    let all = Migrations::new().add(
        1,
        "change",
        F(|s| {
            s.change_table("posts", |t| {
                t.change("votes", |c| {
                    c.bigint();
                });
            });
        }),
    );
    let Err(Error::Irreversible { operation, .. }) = all.check_reversible() else {
        panic!("expected Irreversible");
    };
    assert_eq!(operation, "change_column posts.votes");
}

#[test]
fn change_ops_are_rejected_in_create_table() {
    let all = Migrations::new().add(
        1,
        "bad",
        F(|s| {
            s.create_table("t", |t| {
                t.id();
                t.change_null("id", true);
            });
        }),
    );
    assert!(matches!(
        all.operations(1, Direction::Up),
        Err(Error::Configuration(_))
    ));
}

fn base(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
        t.string("name");
    });
    s.create_table("posts", |t| {
        t.id();
        t.references("author_id", "authors").foreign_key(true);
        t.string("title");
        t.text("body").null();
        t.integer("votes").default(0);
        t.timestamps();
        t.index("title");
    });
}

#[tokio::test]
async fn change_table_change_round_trips() {
    for db in dbs("m_change_table_change").await {
        round_trip(
            &db,
            F(base),
            F(|s| {
                s.change_table("posts", |t| {
                    t.change("votes", |c| {
                        c.bigint().default(0);
                    })
                    .from(|c| {
                        c.integer().default(0);
                    });
                });
            }),
        )
        .await;
    }
}

#[tokio::test]
async fn change_table_change_default_round_trips_and_applies() {
    for db in dbs("m_change_table_default").await {
        round_trip(
            &db,
            F(base),
            F(|s| s.change_table("posts", |t| t.change_default("votes", 0, 7))),
        )
        .await;
        // Applied again: a new row gets the new default.
        let migrator = Migrator::new(
            &db,
            two(
                F(base),
                F(|s| s.change_table("posts", |t| t.change_default("votes", 0, 7))),
            ),
        );
        migrator.up().await.unwrap();
        raw::execute("INSERT INTO authors (name) VALUES ('a')")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute(
            "INSERT INTO posts (author_id, title, created_at, updated_at) \
             VALUES (1, 't', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        )
        .run()
        .on(&db)
        .await
        .unwrap();
        let (votes,): (i32,) = raw::query("SELECT votes FROM posts")
            .one()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(votes, 7, "{:?}", db.dialect());
    }
}

#[tokio::test]
async fn change_table_change_null_round_trips_with_backfill() {
    for db in dbs("m_change_table_null").await {
        round_trip(
            &db,
            F(base),
            F(|s| {
                s.change_table("posts", |t| {
                    t.change_null("body", false).backfill(String::new());
                    t.change_null("title", true);
                });
            }),
        )
        .await;
    }
}

#[tokio::test]
async fn change_null_backfill_fills_rows() {
    for db in dbs("m_change_null_fill").await {
        let migrator = Migrator::new(
            &db,
            two(
                F(base),
                F(|s| {
                    s.change_table("posts", |t| {
                        t.change_null("body", false).backfill("empty".to_owned());
                    });
                }),
            ),
        );
        migrator.up_to(1).await.unwrap();
        raw::execute("INSERT INTO authors (name) VALUES ('a')")
            .run()
            .on(&db)
            .await
            .unwrap();
        raw::execute(
            "INSERT INTO posts (author_id, title, created_at, updated_at) \
             VALUES (1, 't', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        )
        .run()
        .on(&db)
        .await
        .unwrap();
        migrator.up().await.unwrap();
        let (body,): (String,) = raw::query("SELECT body FROM posts")
            .one()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(body, "empty");
        let err = raw::execute(
            "INSERT INTO posts (author_id, title, body, created_at, updated_at) \
             VALUES (1, 't', NULL, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)",
        )
        .run()
        .on(&db)
        .await;
        assert!(err.is_err(), "body is NOT NULL on {:?}", db.dialect());
    }
}

// ---------------------------------------------------------------------------
// 3. references(..).foreign_key(false)

#[tokio::test]
async fn references_without_foreign_key() {
    for db in dbs("m_references_no_fk").await {
        let migrator = Migrator::new(
            &db,
            two(
                F(base),
                F(|s| {
                    s.create_table("comments", |t| {
                        t.id();
                        t.references("post_id", "posts").foreign_key(false);
                    });
                    s.add_reference("posts", "editor_id", "authors")
                        .null()
                        .foreign_key(false);
                }),
            ),
        );
        migrator.up().await.unwrap();
        let lines = snapshot(&db).await;
        let comment_lines: Vec<&String> = lines.iter().filter(|l| l.contains("comments")).collect();
        assert!(
            comment_lines
                .iter()
                .any(|l| l.contains("index_comments_on_post_id")),
            "{comment_lines:?}"
        );
        assert!(
            !lines.iter().any(|l| l.contains("fk_comments")
                || l.contains("fk_posts_editor_id")
                || (l.starts_with("fk|comments"))
                || (l.starts_with("fk|posts|") && l.contains("editor_id"))),
            "{lines:?}"
        );
        assert!(lines.iter().any(|l| l.contains("index_posts_on_editor_id")));
        // No constraint: a dangling id is accepted.
        raw::execute("INSERT INTO comments (post_id) VALUES (999)")
            .run()
            .on(&db)
            .await
            .unwrap();
        // And it reverts.
        migrator.down(1).await.unwrap();
    }
}

#[tokio::test]
async fn references_default_adds_no_foreign_key_and_true_adds_one() {
    // Rails `t.references` defaults to `foreign_key: false` (schema_definitions.rb:207, D1835).
    for db in dbs("m_references_fk").await {
        let migrator = Migrator::new(
            &db,
            two(
                F(base),
                F(|s| {
                    s.create_table("comments", |t| {
                        t.id();
                        t.references("post_id", "posts");
                    });
                    s.create_table("notes", |t| {
                        t.id();
                        t.references("post_id", "posts").foreign_key(true);
                    });
                }),
            ),
        );
        migrator.up().await.unwrap();
        raw::execute("INSERT INTO comments (post_id) VALUES (999)")
            .run()
            .on(&db)
            .await
            .unwrap();
        let err = raw::execute("INSERT INTO notes (post_id) VALUES (999)")
            .run()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::ForeignKeyViolation { .. }), "{err:?}");
    }
}

// ---------------------------------------------------------------------------
// 4. Index desc / length / where

async fn index_sql(db: &Db, name: &str) -> String {
    let sql = match db.dialect() {
        Dialect::Postgres => format!("SELECT indexdef FROM pg_indexes WHERE schemaname = current_schema() AND indexname = '{name}'"),
        _ => format!("SELECT sql FROM sqlite_master WHERE name = '{name}'"),
    };
    let (text,): (String,) = raw::query(&sql).one().on(db).await.unwrap();
    text
}

#[tokio::test]
async fn index_desc_and_length() {
    for db in dbs("m_index_desc").await {
        let op = F(|s| {
            s.add_index("posts", ["title", "created_at"])
                .desc("created_at")
                .length("title", 10)
                .where_("body IS NOT NULL");
        });
        round_trip(&db, F(base), op).await;
        let migrator = Migrator::new(
            &db,
            two(
                F(base),
                F(|s| {
                    s.add_index("posts", ["title", "created_at"])
                        .desc("created_at")
                        .length("title", 10)
                        .where_("body IS NOT NULL");
                }),
            ),
        );
        migrator.up().await.unwrap();
        let sql = index_sql(&db, "index_posts_on_title_and_created_at").await;
        assert!(
            sql.contains("created_at DESC") || sql.contains("\"created_at\" DESC"),
            "{sql}"
        );
        assert!(
            !sql.contains("title DESC") && !sql.contains("\"title\" DESC"),
            "{sql}"
        );
        assert!(!sql.contains("10"), "length is not rendered: {sql}");
        assert!(sql.to_uppercase().contains("WHERE"), "{sql}");
    }
}

#[test]
fn index_options_are_recorded_and_planned() {
    let ops = recorded(|s| {
        s.add_index("posts", ["title", "created_at"])
            .desc("created_at")
            .length("title", 10);
    });
    let RecordedOp::AddIndex(index) = &ops[0] else {
        panic!("{ops:?}");
    };
    assert_eq!(index.desc, ["created_at"]);
    assert_eq!(index.lengths, [("title".to_owned(), 10)]);
    let db_free = Migrations::new().add(1, "base", F(base)).add(
        2,
        "idx",
        F(|s| {
            s.add_index("posts", ["title", "created_at"])
                .desc("created_at")
                .length("title", 10);
        }),
    );
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let plan = plan(db_free.clone(), dialect);
        assert!(
            plan.iter().any(|l| l
                == "CREATE INDEX \"index_posts_on_title_and_created_at\" ON \"posts\" (\"title\", \"created_at\" DESC)"),
            "{plan:?}"
        );
    }
}

fn plan(all: Migrations, dialect: Dialect) -> Vec<String> {
    // `plan` needs a Migrator, which needs a Db; build one lazily on SQLite.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        Migrator::new(&db, all)
            .plan(Direction::Up, dialect)
            .unwrap()
    })
}

#[test]
fn index_option_on_a_column_not_in_the_index_is_rejected() {
    let all = Migrations::new().add(
        1,
        "bad",
        F(|s| {
            s.add_index("posts", "title").desc("body");
        }),
    );
    let Err(Error::Configuration(message)) = all.operations(1, Direction::Up) else {
        panic!("expected Configuration");
    };
    assert!(message.contains("`body`"), "{message}");
}

// ---------------------------------------------------------------------------
// 5. Migrator::current_version

#[tokio::test]
async fn current_version_follows_the_applied_rows() {
    for db in dbs("m_current_version").await {
        let all = Migrations::new()
            .add(
                20_260_101_000_001,
                "authors",
                F(|s| {
                    s.create_table("authors", |t| {
                        t.id();
                    });
                }),
            )
            .add(
                20_260_101_000_002,
                "tags",
                F(|s| {
                    s.create_table("tags", |t| {
                        t.id();
                    });
                }),
            );
        let migrator = Migrator::new(&db, all);
        assert_eq!(migrator.current_version().await.unwrap(), None);
        migrator.up_to(20_260_101_000_001).await.unwrap();
        assert_eq!(
            migrator.current_version().await.unwrap(),
            Some(20_260_101_000_001)
        );
        migrator.up().await.unwrap();
        assert_eq!(
            migrator.current_version().await.unwrap(),
            Some(20_260_101_000_002)
        );
        migrator.down(1).await.unwrap();
        assert_eq!(
            migrator.current_version().await.unwrap(),
            Some(20_260_101_000_001)
        );
        migrator.down(1).await.unwrap();
        assert_eq!(migrator.current_version().await.unwrap(), None);
    }
}

// ---------------------------------------------------------------------------
// The guide's examples (docs/guide/migrations.md §3.3, §3.6, §3.7, §4.4, §5.1),
// verbatim.

pub struct GuideChangeTable;
impl Change for GuideChangeTable {
    fn change(&self, s: &mut Schema) {
        s.change_table("books", |t| {
            t.change("isbn", |c| {
                c.string().limit(20);
            })
            .from(|c| {
                c.string().limit(13);
            });
            t.change_default("pages", 0, 1);
            t.change_null("title", false)
                .backfill("untitled".to_owned());
            t.references("shelf_id", "shelves")
                .null()
                .foreign_key(false);
            t.index(["author", "published_on"])
                .desc("published_on")
                .where_("published_on IS NOT NULL");
        });
    }
}

fn guide_books(s: &mut Schema) {
    s.create_table("books", |t| {
        t.id();
        t.string("isbn").limit(13);
        t.string("title").null();
        t.string("author");
        t.date("published_on").null();
        t.integer("pages").default(0);
    });
}

#[test]
fn guide_recorded_example() {
    let mut s = Schema::new();
    s.revert(|s| s.rename_table("books", "volumes"));
    assert_eq!(
        s.recorded(),
        [RecordedOp::RenameTable {
            from: "volumes".to_owned(),
            to: "books".to_owned(),
        }]
    );
}

#[tokio::test]
async fn guide_change_table_example_round_trips() {
    for db in dbs("m_guide_change_table").await {
        round_trip(&db, F(guide_books), GuideChangeTable).await;
    }
}

#[tokio::test]
async fn guide_current_version_example() -> loco_orm::Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let all = Migrations::new().add(20_261_203_120_000, "create_books", F(guide_books));
    let migrator = Migrator::new(&db, all);
    migrator.up().await?;
    if let Some(version) = migrator.current_version().await? {
        println!("schema at {version}");
    }
    assert_eq!(migrator.current_version().await?, Some(20_261_203_120_000));
    Ok(())
}

#[tokio::test]
async fn guide_index_example_round_trips() {
    for db in dbs("m_guide_index").await {
        round_trip(
            &db,
            F(guide_books),
            F(|s| {
                s.add_index("books", ["author", "published_on"])
                    .desc("published_on")
                    .length("author", 10)
                    .where_("published_on IS NOT NULL");
            }),
        )
        .await;
    }
}

// ---------------------------------------------------------------------------
// Inferred foreign-key columns singularize like Rails (`status` is `status_id`, not `statu_id`).

#[test]
fn inferred_foreign_key_columns_use_the_shared_inflector() {
    let ops = recorded(|s| {
        for table in ["status", "analysis", "mice", "people"] {
            s.add_foreign_key("things", table);
        }
    });
    let columns: Vec<String> = ops
        .iter()
        .map(|op| match op {
            RecordedOp::AddForeignKey(fk) => fk.columns.join(","),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        columns,
        ["status_id", "analysis_id", "mouse_id", "person_id"]
    );
}
