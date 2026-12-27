//! `has_column`, `has_index`, `has_foreign_key` and `has_check`, and a foreign key found by its
//! column alone.
use std::cell::RefCell;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::{
    CheckMatch, ColumnMatch, DbColumnType, ForeignKeyMatch, IndexMatch, Reflect,
};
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

/// Every option counts, and one that is not given is not asked about.
#[tokio::test]
async fn every_option_given_has_to_hold() {
    for db in dbs("own_mg_asked").await {
        up(&db, 1, library).await.unwrap();
        let schema = db.schema();
        let title = || ColumnMatch::named("title");
        let price = || ColumnMatch::named("price");
        for (wanted, is) in [
            (title(), true),
            (ColumnMatch::named("name"), false),
            (title().ty(DbColumnType::Varchar), true),
            (title().ty(DbColumnType::Integer), false),
            (title().limit(80), true),
            (title().limit(None), false),
            (title().null(false).default("none"), true),
            (title().null(true), false),
            (title().default(None), false),
            (title().comment(None), true),
            (title().comment("a title"), false),
            (title().sql_type("int4"), false),
            (price().precision(8).scale(2).default(None), true),
            (price().precision(9), false),
            (price().scale(None), false),
        ] {
            let has = schema.has_column("books", &wanted).await.unwrap();
            assert_eq!(has, is, "{:?}: {wanted:?}", db.dialect());
        }
        let on_title = || IndexMatch::on("title");
        for (wanted, is) in [
            (on_title(), true),
            (IndexMatch::on(["title", "price"]), true),
            (IndexMatch::on(["price", "title"]), false),
            (on_title().unique(true).name("by_title"), true),
            (on_title().unique(false), false),
            (on_title().name("by_price"), false),
            (IndexMatch::named("by_title"), true),
            (IndexMatch::named("by_title").unique(false), false),
            (on_title().valid(true).nulls_not_distinct(false), true),
            (on_title().valid(false), false),
            (on_title().nulls_not_distinct(true), false),
            (on_title().include("price"), false),
        ] {
            let has = schema.has_index("books", &wanted).await.unwrap();
            assert_eq!(has, is, "{:?}: {wanted:?}", db.dialect());
        }
        let to_authors = || ForeignKeyMatch::to("authors");
        for (wanted, is) in [
            (to_authors(), true),
            (ForeignKeyMatch::to("shops"), false),
            (to_authors().column("editor_id").primary_key("id"), true),
            (to_authors().column("shop_id"), false),
            (to_authors().primary_key("code"), false),
            (ForeignKeyMatch::on("editor_id").validated(true), true),
            (ForeignKeyMatch::on("editor_id").validated(false), false),
            (ForeignKeyMatch::on(["author_id", "editor_id"]), false),
            (ForeignKeyMatch::named("by_editor"), false),
        ] {
            let has = schema.has_foreign_key("books", &wanted).await.unwrap();
            assert_eq!(has, is, "{:?}: {wanted:?}", db.dialect());
        }
        for (wanted, is) in [
            (CheckMatch::named("price_ok").validated(true), true),
            (CheckMatch::named("price_ok").validated(false), false),
            (CheckMatch::named("title_ok"), false),
        ] {
            let has = schema.has_check("books", &wanted).await.unwrap();
            assert_eq!(has, is, "{:?}: {wanted:?}", db.dialect());
        }
    }
}

/// `t.has_index` sees the options, and what the block did to the indexes above it: by columns, by
/// name, and through a renamed index or column.
#[tokio::test]
async fn a_block_knows_the_indexes_it_changed() {
    thread_local! {
        static SEEN: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
    }
    for db in dbs("own_mg_asked_block").await {
        up(&db, 1, library).await.unwrap();
        up(&db, 2, |s| {
            s.change_table("books", |t| {
                let unique = || IndexMatch::on("title").unique(true);
                let mut seen = vec![
                    t.has_index(&unique()),
                    !t.has_index(&IndexMatch::on("title").unique(false)),
                ];
                t.rename_index("by_title", "by_name");
                seen.push(t.has_index(&unique().name("by_name")));
                t.remove_index_named("by_name");
                seen.push(!t.index_exists("title"));
                t.index("price");
                t.rename("price", "cost");
                let derived = IndexMatch::on("cost").name("index_books_on_cost");
                seen.push(t.has_index(&derived.unique(false)));
                seen.push(t.has_index(&IndexMatch::on(["title", "cost"])));
                SEEN.set(seen);
            });
        })
        .await
        .unwrap();
        assert_eq!(SEEN.take(), [true; 6], "{:?}", db.dialect());
        let schema = db.schema();
        let derived = IndexMatch::on("cost").name("index_books_on_cost");
        assert!(schema.has_index("books", &derived).await.unwrap());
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
                missing.contains("Table 'books' has no foreign key for column editor_id"),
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
    let wanted = ForeignKeyMatch::on("editor_id").validated(true);
    assert!(!db.schema().has_foreign_key("books", &wanted).await.unwrap());
    up(&db, 2, |s| s.validate_foreign_key_on("books", "editor_id"))
        .await
        .unwrap();
    assert!(db.schema().has_foreign_key("books", &wanted).await.unwrap());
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
        let wanted = IndexMatch::on("title").name("by_title").unique(true);
        assert!(
            db.schema().has_index("books", &wanted).await.unwrap(),
            "{dialect:?}"
        );
        db.close().await;
        for config in [&from, &to] {
            tasks.drop_with(config).await.unwrap();
        }
    }
}
