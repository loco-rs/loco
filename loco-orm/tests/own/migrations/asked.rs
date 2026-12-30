//! `column_exists_with`, `index_exists_with`, `foreign_key_exists_with` and
//! `check_constraint_exists_with`, and a foreign key found by its column alone.
use std::cell::RefCell;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::{DbCheck, DbColumn, DbColumnType, DbForeignKey, DbIndex, Reflect};
use loco_orm::migrate::{DatabaseTasks, DbConfig, TableNames};
use loco_orm::{Dialect, Error};

use super::common::{dbs, pg, pg_server_url, F};
use super::support::File;
use super::{down, up};

fn library(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
    });
    s.create_table("books", |t| {
        t.id();
        t.string("title").limit(80).default("none");
        t.decimal("price", 8, 2).null();
        t.bigint("author_id").null();
        t.bigint("editor_id").null();
        t.index("title").name("by_title").unique();
        t.index(["title", "price"]);
        t.foreign_key("authors");
        t.foreign_key("authors").column("editor_id");
        t.check_constraint("price_ok", "price > 0");
    });
}

/// Rails' `column_exists?`, `index_exists?`, `foreign_key_exists?` and `check_constraint_exists?` with
/// options: the closure decides, and only about the object that was named.
#[tokio::test]
async fn every_option_given_has_to_hold() {
    for db in dbs("own_mg_asked").await {
        up(&db, 1, library).await.unwrap();
        let schema = db.schema();
        let mut wrong = Vec::new();
        type OfColumn = fn(&DbColumn) -> bool;
        let columns: [(&str, OfColumn, bool); 9] = [
            ("title", |c| c.ty == DbColumnType::Varchar, true),
            ("title", |c| c.ty == DbColumnType::Integer, false),
            ("title", |c| c.limit == Some(80), true),
            ("title", |c| c.limit.is_none(), false),
            (
                "title",
                |c| !c.null && c.default_text() == Some("none"),
                true,
            ),
            ("title", |c| c.comment.is_some(), false),
            ("name", |_| true, false),
            (
                "price",
                |c| (c.precision, c.scale) == (Some(8), Some(2)),
                true,
            ),
            ("price", |c| c.precision == Some(9), false),
        ];
        for (at, (name, with, is)) in columns.into_iter().enumerate() {
            let has = schema.column_exists_with("books", name, with).await;
            if has.unwrap() != is {
                wrong.push(("column", at));
            }
        }
        type OfIndex = fn(&DbIndex) -> bool;
        let indexes: [(&[&str], OfIndex, bool); 8] = [
            (&["title", "price"], |_| true, true),
            (&["price", "title"], |_| true, false),
            (&["title"], |i| i.unique && i.name == "by_title", true),
            (&["title"], |i| !i.unique, false),
            (&["title"], |i| i.name == "by_price", false),
            (&["title"], |i| i.valid && !i.nulls_not_distinct, true),
            (&["title"], |i| !i.include.is_empty(), false),
            (&[], |i| i.name == "by_title", true),
        ];
        for (at, (on, with, is)) in indexes.into_iter().enumerate() {
            if schema.index_exists_with("books", on, with).await.unwrap() != is {
                wrong.push(("index", at));
            }
        }
        type OfKey = fn(&DbForeignKey) -> bool;
        let keys: [(OfKey, bool); 6] = [
            (
                |k| k.to_table == "authors" && k.column() == "editor_id",
                true,
            ),
            (|k| k.to_table == "shops", false),
            (|k| k.primary_keys == ["code"], false),
            (|k| k.column() == "editor_id" && k.validated, true),
            (|k| k.column() == "editor_id" && !k.validated, false),
            (|k| k.columns == ["author_id", "editor_id"], false),
        ];
        for (at, (with, is)) in keys.into_iter().enumerate() {
            if schema.foreign_key_exists_with("books", with).await.unwrap() != is {
                wrong.push(("foreign key", at));
            }
        }
        type OfCheck = fn(&DbCheck) -> bool;
        let checks: [(OfCheck, bool); 3] = [
            (
                |c| c.name.as_deref() == Some("price_ok") && c.validated,
                true,
            ),
            (
                |c| c.name.as_deref() == Some("price_ok") && !c.validated,
                false,
            ),
            (|c| c.name.as_deref() == Some("title_ok"), false),
        ];
        for (at, (with, is)) in checks.into_iter().enumerate() {
            let has = schema.check_constraint_exists_with("books", with).await;
            if has.unwrap() != is {
                wrong.push(("check", at));
            }
        }
        assert!(wrong.is_empty(), "{:?}: {wrong:?}", db.dialect());
    }
}

/// `t.index_exists_with` sees the options, and what the block did to the indexes above it: by columns,
/// by name, and through a renamed index or column.
#[tokio::test]
async fn a_block_knows_the_indexes_it_changed() {
    thread_local! {
        static SEEN: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    }
    for db in dbs("own_mg_asked_block").await {
        up(&db, 1, library).await.unwrap();
        up(&db, 2, |s| {
            s.change_table("books", |t| {
                let mut seen = vec![
                    t.index_exists_with("title", |i| i.unique),
                    !t.index_exists_with("title", |i| !i.unique),
                ];
                t.rename_index("by_title", "by_name");
                seen.push(t.index_exists_with("title", |i| i.unique && i.name == "by_name"));
                t.remove_index_named("by_name");
                seen.push(!t.index_exists("title"));
                t.index("price");
                t.rename("price", "cost");
                seen.push(
                    t.index_exists_with("cost", |i| !i.unique && i.name == "index_books_on_cost"),
                );
                seen.push(t.index_exists(["title", "cost"]));
                SEEN.set(seen);
            });
        })
        .await
        .unwrap();
        assert_eq!(SEEN.take(), [true; 6], "{:?}", db.dialect());
        let schema = db.schema();
        let derived =
            schema.index_exists_with("books", &["cost"], |i| i.name == "index_books_on_cost");
        assert!(derived.await.unwrap());
    }
}

/// `remove_foreign_key table, column: ".."`: the referenced table is not named, so nothing can put
/// the key back.
#[tokio::test]
async fn a_key_is_removed_by_its_column_alone() {
    let inside: fn(&mut Schema) = |s| {
        s.change_table("books", |t| {
            t.remove_foreign_key_on("editor_id");
        });
    };
    let outside: fn(&mut Schema) = |s| {
        s.remove_foreign_key_on("books", "editor_id");
    };
    for (at, change) in [inside, outside].into_iter().enumerate() {
        for db in dbs(&format!("own_mg_asked_remove{at}")).await {
            up(&db, 1, library).await.unwrap();
            up(&db, 2, change).await.unwrap();
            let keys = db.schema().foreign_keys("books").await.unwrap();
            assert_eq!(keys.len(), 1, "{:?}", db.dialect());
            assert_eq!(keys[0].column(), "author_id");
            let back = down(&db, 2, change).await;
            assert!(matches!(back, Err(Error::Irreversible { .. })), "{back:?}");
            let again = up(&db, 3, |s| {
                s.remove_foreign_key_on("books", "editor_id");
            });
            let missing = again.await.unwrap_err().to_string();
            assert!(
                missing.contains("Table 'books' has no foreign key for column: editor_id"),
                "{missing}"
            );
            up(&db, 4, |s| {
                s.remove_foreign_key_on("books", "editor_id").if_exists();
            })
            .await
            .unwrap();
        }
    }
}

/// `validate_foreign_key table, column: ".."`.
#[tokio::test]
async fn a_key_is_validated_by_its_column_alone() {
    let Some(db) = pg("own_mg_asked_validate").await else {
        return;
    };
    up(&db, 1, |s| {
        library(s);
        s.remove_foreign_key_on("books", "editor_id");
        s.add_foreign_key("books", "authors")
            .column("editor_id")
            .validate(false);
    })
    .await
    .unwrap();
    let validated = |k: &DbForeignKey| k.column() == "editor_id" && k.validated;
    let schema = db.schema();
    let before = schema.foreign_key_exists_with("books", validated).await;
    assert!(!before.unwrap());
    up(&db, 2, |s| s.validate_foreign_key_on("books", "editor_id"))
        .await
        .unwrap();
    let after = schema.foreign_key_exists_with("books", validated).await;
    assert!(after.unwrap());
}

/// With a table prefix, a key found by its name or column alone still has no table to be asked for.
#[tokio::test]
async fn a_key_is_found_without_its_table_under_a_prefix() {
    let by_column: fn(&mut Schema) = |s| {
        s.remove_foreign_key_on("books", "editor_id");
    };
    let by_name: fn(&mut Schema) = |s| {
        s.remove_foreign_key_named("books", "by_editor");
    };
    for (at, change) in [by_column, by_name].into_iter().enumerate() {
        for db in dbs(&format!("own_mg_asked_prefix{at}")).await {
            let all = Migrations::new()
                .table_names(&TableNames::new("p_", "_s"))
                .add(
                    1,
                    "library",
                    F(|s| {
                        s.create_table("authors", |t| {
                            t.id();
                        });
                        s.create_table("books", |t| {
                            t.id();
                            t.bigint("editor_id").null();
                            t.foreign_key("authors")
                                .column("editor_id")
                                .name("by_editor");
                        });
                    }),
                )
                .add(2, "change", F(change));
            let ran = Migrator::new(&db, all).up().await;
            assert!(ran.is_ok(), "{:?} {at}: {ran:?}", db.dialect());
            let keys = db.schema().foreign_keys("p_books_s").await.unwrap();
            assert!(keys.is_empty(), "{keys:?}");
        }
    }
}

/// `DatabaseTasks::structure_dump` and `structure_load` need no registered task for a database
/// loco-orm knows.
#[tokio::test]
async fn the_built_in_tasks_dump_and_load_a_structure() {
    let dir = File::new("tasks_structure");
    let file = dir.0.join("structure.sql");
    let file = file.to_str().unwrap();
    let mut urls = vec![(
        Dialect::Sqlite,
        ["from", "to"].map(|name| format!("sqlite://{}/{name}.db", dir.0.display())),
    )];
    if let Ok(server) = pg_server_url() {
        let (base, _) = server.rsplit_once('/').unwrap();
        urls.push((
            Dialect::Postgres,
            ["from", "to"].map(|name| format!("{base}/own_mg_structure_{name}")),
        ));
    }
    let tasks = DatabaseTasks::new("db");
    for (dialect, urls) in urls {
        let [from, to] = urls.map(|url| DbConfig::primary(&url));
        for config in [&from, &to] {
            let _ = tasks.drop_with(config).await;
            tasks.create_with(config).await.unwrap();
        }
        let db = loco_orm::Db::connect(&from.url).await.unwrap();
        up(&db, 1, library).await.unwrap();
        db.close().await;
        tasks.structure_dump(&from, file, None).await.unwrap();
        tasks.structure_load(&to, file, None).await.unwrap();
        let db = loco_orm::Db::connect(&to.url).await.unwrap();
        let schema = db.schema();
        let loaded =
            schema.index_exists_with("books", &["title"], |i| i.unique && i.name == "by_title");
        assert!(loaded.await.unwrap(), "{dialect:?}");
        db.close().await;
        for config in [&from, &to] {
            tasks.drop_with(config).await.unwrap();
        }
    }
}

/// A key someone dropped by hand is an error, but not for `if_exists`.
#[tokio::test]
async fn a_key_dropped_by_hand_is_passed_over() {
    let Some(db) = pg("own_mg_asked_by_hand").await else {
        return;
    };
    let and_then = |change: fn(&mut Schema)| {
        Migrations::new()
            .add(1, "library", F(library))
            .add(2, "drop", F(change))
    };
    let first = Migrator::new(&db, and_then(|_| {}));
    first.up_to(1).await.unwrap();
    for key in db.schema().foreign_keys("books").await.unwrap() {
        let sql = format!(
            "ALTER TABLE books DROP CONSTRAINT \"{}\"",
            key.name.unwrap()
        );
        super::run(&db, &sql).await;
    }
    let plain = and_then(|s| _ = s.remove_foreign_key_on("books", "editor_id"));
    let refused = Migrator::new(&db, plain).up().await.unwrap_err();
    let said = refused.to_string();
    assert!(said.contains("has no foreign key for"), "{said}");
    let asks = and_then(|s| _ = s.remove_foreign_key_on("books", "editor_id").if_exists());
    Migrator::new(&db, asks).up().await.unwrap();
}
