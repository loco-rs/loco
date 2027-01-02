//! What a rename leaves under its old name: the check of a list of values, and the indexes of a
//! table that SQL made.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::Reflect;
use loco_orm::{raw, Db};

use super::common::{dbs, sqlite, F};

async fn up(db: &Db, all: &Migrations) {
    Migrator::new(db, all.clone()).up().await.unwrap();
}

async fn down(db: &Db, all: &Migrations) {
    Migrator::new(db, all.clone()).down(1).await.unwrap();
}

/// Whether `column` of `table` takes `value`; the row goes again.
async fn takes(db: &Db, table: &str, column: &str, value: &str) -> bool {
    let sql = format!("INSERT INTO {table} ({column}) VALUES ('{value}')");
    let took = raw::execute(&sql).run().on(db).await.is_ok();
    let clean = format!("DELETE FROM {table}");
    raw::execute(&clean).run().on(db).await.unwrap();
    took
}

async fn checks(db: &Db, table: &str) -> usize {
    db.schema()
        .table(table)
        .await
        .unwrap()
        .unwrap()
        .checks
        .len()
}

async fn indexes(db: &Db, table: &str) -> Vec<String> {
    let found = db.schema().indexes(table).await.unwrap();
    found.into_iter().map(|i| i.name).collect()
}

fn made() -> Migrations {
    Migrations::new().add(
        1,
        "made",
        F(|s| {
            s.create_table("rn_posts", |t| {
                t.id();
                t.enum_text("status", ["draft", "published"]);
            });
        }),
    )
}

/// Up, down and up again: `gone` is taken only while the change is there, and one check is left.
async fn gone_comes_and_goes(db: &Db, all: &Migrations, table: &str, column: &str, kept: usize) {
    for _ in 0..2 {
        up(db, all).await;
        assert!(takes(db, table, column, "gone").await);
        assert!(takes(db, table, column, "draft").await);
        assert!(!takes(db, table, column, "other").await);
        assert_eq!(checks(db, table).await, 1 + kept);
        down(db, all).await;
        assert!(!takes(db, table, column, "gone").await);
        assert!(takes(db, table, column, "draft").await);
        assert_eq!(checks(db, table).await, 1 + kept);
    }
}

#[tokio::test]
async fn a_renamed_column_gets_a_new_list() {
    for db in dbs("own_mg_rename_list").await {
        let renamed = made().add(
            2,
            "renamed",
            F(|s| {
                s.rename_column("rn_posts", "status", "state");
            }),
        );
        let all = renamed.clone().add(
            3,
            "changed",
            F(|s| {
                s.change_column("rn_posts", "state", |c| {
                    c.enum_text(["draft", "published", "gone"]);
                })
                .from(|c| {
                    c.enum_text(["draft", "published"]);
                });
            }),
        );
        up(&db, &renamed).await;
        gone_comes_and_goes(&db, &all, "rn_posts", "state", 0).await;
    }
}

#[tokio::test]
async fn a_renamed_table_gets_a_new_list() {
    for db in dbs("own_mg_rename_list_table").await {
        let renamed = made().add(
            2,
            "renamed",
            F(|s| {
                s.rename_table("rn_posts", "rn_papers");
            }),
        );
        let all = renamed.clone().add(
            3,
            "changed",
            F(|s| {
                s.change_column("rn_papers", "status", |c| {
                    c.enum_text(["draft", "published", "gone"]);
                })
                .from(|c| {
                    c.enum_text(["draft", "published"]);
                });
            }),
        );
        up(&db, &renamed).await;
        gone_comes_and_goes(&db, &all, "rn_papers", "status", 0).await;
    }
}

/// A new column with the name of a renamed one meets the check that kept that name.
#[tokio::test]
async fn a_list_whose_name_another_column_has() {
    for db in dbs("own_mg_rename_list_taken").await {
        let all = made()
            .add(
                2,
                "renamed",
                F(|s| {
                    s.rename_column("rn_posts", "status", "state");
                    s.add_column("rn_posts", "status", |c| {
                        c.string().null();
                    });
                }),
            )
            .add(
                3,
                "changed",
                F(|s| {
                    s.change_column("rn_posts", "status", |c| {
                        c.enum_text(["a", "b"]).null();
                    })
                    .from(|c| {
                        c.string().null();
                    });
                }),
            );
        for _ in 0..2 {
            up(&db, &all).await;
            assert_eq!(checks(&db, "rn_posts").await, 2);
            down(&db, &all).await;
            assert_eq!(checks(&db, "rn_posts").await, 1);
            assert!(!takes(&db, "rn_posts", "state", "other").await);
        }
    }
}

/// A list written in SQL is replaced; a check with a name of its own is not.
#[tokio::test]
async fn a_list_written_in_sql() {
    for db in dbs("own_mg_rename_list_sql").await {
        let sql = Migrations::new().add(
            1,
            "made",
            F(|s| {
                s.execute(
                    "CREATE TABLE rn_notes (id INTEGER, status VARCHAR(20) NOT NULL \
                     CHECK (status IN ('draft', 'published')), \
                     CONSTRAINT short CHECK (length(status) < 12))",
                );
            }),
        );
        let all = sql.clone().add(
            2,
            "changed",
            F(|s| {
                s.change_column("rn_notes", "status", |c| {
                    c.enum_text(["draft", "published", "gone"]);
                })
                .from(|c| {
                    c.enum_text(["draft", "published"]);
                });
            }),
        );
        up(&db, &sql).await;
        gone_comes_and_goes(&db, &all, "rn_notes", "status", 1).await;
    }
}

fn sql_table() -> Migrations {
    Migrations::new().add(
        1,
        "made",
        F(|s| {
            s.execute("CREATE TABLE rn_raw (id INTEGER, title TEXT, body TEXT)");
            s.execute("CREATE INDEX index_rn_raw_on_title ON rn_raw (title)");
            s.execute("CREATE INDEX index_rn_raw_on_body ON rn_raw (body)");
            s.execute("CREATE UNIQUE INDEX by_hand ON rn_raw (title, id)");
        }),
    )
}

/// The indexes before, after the last migration, and before again.
async fn names_follow(all: Migrations, schema: &str, table: &str, after: &[&str]) {
    for db in dbs(schema).await {
        up(&db, &sql_table()).await;
        let before = indexes(&db, "rn_raw").await;
        for _ in 0..2 {
            up(&db, &all).await;
            let mut found = indexes(&db, table).await;
            found.sort();
            assert_eq!(found, after);
            down(&db, &all).await;
            let (mut now, mut before) = (indexes(&db, "rn_raw").await, before.clone());
            now.sort();
            before.sort();
            assert_eq!(now, before);
        }
    }
}

#[tokio::test]
async fn the_indexes_of_a_table_made_in_sql_follow_its_name() {
    let all = sql_table().add(
        2,
        "renamed",
        F(|s| {
            s.rename_table("rn_raw", "rn_cooked");
        }),
    );
    let after = [
        "by_hand",
        "index_rn_cooked_on_body",
        "index_rn_cooked_on_title",
    ];
    names_follow(all, "own_mg_rename_raw", "rn_cooked", &after).await;
}

#[tokio::test]
async fn the_indexes_of_a_table_made_in_sql_follow_a_column() {
    let all = sql_table().add(
        2,
        "renamed",
        F(|s| {
            s.rename_column("rn_raw", "title", "name");
        }),
    );
    let after = ["by_hand", "index_rn_raw_on_body", "index_rn_raw_on_name"];
    names_follow(all, "own_mg_rename_raw_column", "rn_raw", &after).await;
}

#[tokio::test]
async fn a_rename_and_a_removed_index_in_one_migration() {
    let all = sql_table().add(
        2,
        "renamed",
        F(|s| {
            s.rename_table("rn_raw", "rn_cooked");
            s.remove_index("rn_cooked", ["body"]);
        }),
    );
    let after = ["by_hand", "index_rn_cooked_on_title"];
    names_follow(all, "own_mg_rename_raw_remove", "rn_cooked", &after).await;
}

/// A rename and a new list in one migration, and a check that has a name of its own.
#[tokio::test]
async fn a_rename_and_a_new_list_in_one_migration() {
    for db in dbs("own_mg_rename_list_one").await {
        let named = made().add(
            2,
            "named",
            F(|s| {
                s.add_check_constraint(
                    "rn_posts",
                    "known_check",
                    "status IN ('draft', 'published', 'gone', 'x')",
                );
            }),
        );
        let all = named.clone().add(
            3,
            "changed",
            F(|s| {
                s.rename_column("rn_posts", "status", "state");
                s.change_column("rn_posts", "state", |c| {
                    c.enum_text(["draft", "published", "gone"]);
                })
                .from(|c| {
                    c.enum_text(["draft", "published"]);
                });
            }),
        );
        up(&db, &named).await;
        for _ in 0..2 {
            up(&db, &all).await;
            assert!(takes(&db, "rn_posts", "state", "gone").await);
            assert!(!takes(&db, "rn_posts", "state", "x").await);
            assert_eq!(checks(&db, "rn_posts").await, 2);
            down(&db, &all).await;
            assert!(!takes(&db, "rn_posts", "status", "gone").await);
            assert_eq!(checks(&db, "rn_posts").await, 2);
        }
    }
}

/// The same when the changes of a table are one statement.
#[tokio::test]
async fn a_new_list_in_a_bulk_change() {
    for db in dbs("own_mg_rename_list_bulk").await {
        let renamed = made().add(
            2,
            "renamed",
            F(|s| {
                s.rename_column("rn_posts", "status", "state");
            }),
        );
        let all = renamed.clone().add(
            3,
            "changed",
            F(|s| {
                s.change_table_bulk("rn_posts", |t| {
                    t.change("state", |c| {
                        c.enum_text(["draft", "published", "gone"]);
                    })
                    .from(|c| {
                        c.enum_text(["draft", "published"]);
                    });
                    t.string("note").null();
                });
            }),
        );
        up(&db, &renamed).await;
        gone_comes_and_goes(&db, &all, "rn_posts", "state", 0).await;
    }
}

/// An index declared with an expression follows its table; one written in SQL on a column and an
/// expression keeps its name.
#[tokio::test]
async fn indexes_with_expressions() {
    let declared = Migrations::new()
        .add(
            1,
            "made",
            F(|s| {
                s.create_table("rn_exprs", |t| {
                    t.id();
                    t.string("title");
                });
                s.add_index("rn_exprs", ["title"])
                    .expression("lower(title)");
            }),
        )
        .add(
            2,
            "renamed",
            F(|s| {
                s.rename_table("rn_exprs", "rn_texts");
            }),
        );
    for db in dbs("own_mg_rename_expression").await {
        up(&db, &declared).await;
        let names = indexes(&db, "rn_texts").await;
        assert_eq!(names, ["index_rn_texts_on_title"]);
        down(&db, &declared).await;
    }

    let db = sqlite().await;
    let all = Migrations::new()
        .add(
            1,
            "made",
            F(|s| {
                s.execute("CREATE TABLE rn_mixed (id INTEGER PRIMARY KEY, a TEXT, b TEXT)");
                s.execute("CREATE INDEX index_rn_mixed_on_a ON rn_mixed (lower(b), a)");
            }),
        )
        .add(
            2,
            "renamed",
            F(|s| {
                s.rename_table("rn_mixed", "rn_other");
            }),
        );
    up(&db, &all).await;
    assert_eq!(indexes(&db, "rn_other").await, ["index_rn_mixed_on_a"]);
}
