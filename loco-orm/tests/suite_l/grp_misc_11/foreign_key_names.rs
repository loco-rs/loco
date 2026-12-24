//! A foreign key is found by what it is, whatever its name in this database.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DumpOptions, Migrator};
use loco_orm::{raw, Db, Reflect};

fn renamed() -> Migrations {
    Migrations::new()
        .add(
            1,
            "tables",
            F(|s| {
                s.create_table("authors", |t| {
                    t.id();
                });
                s.create_table("gadgets", |t| {
                    t.id();
                    t.references("author_id", "authors").foreign_key(true);
                });
            }),
        )
        .add(
            2,
            "rename",
            F(|s| {
                s.rename_table("gadgets", "widgets");
            }),
        )
}

fn removed() -> Migrations {
    renamed().add(
        3,
        "remove",
        F(|s| {
            s.remove_foreign_key("widgets", "authors")
                .column("author_id");
        }),
    )
}

async fn names(db: &Db) -> Vec<Option<String>> {
    let keys = db.schema().foreign_keys("widgets").await.unwrap();
    keys.into_iter().map(|k| k.name).collect()
}

#[tokio::test]
async fn the_dump_names_a_key_whose_name_the_loader_would_not_derive() {
    for db in common::dbs("fk_dump").await {
        Migrator::new(&db, renamed()).up().await.unwrap();
        let name = names(&db).await[0].clone().unwrap();
        assert!(name.starts_with("fk_rails_"), "{name}");
        let options = DumpOptions::default();
        let text = db.dump_schema(&options).await.unwrap().render();
        assert!(text.contains(&format!(".name(\"{name}\")")), "{text}");

        // A key that kept its table and column is written without a name.
        Migrator::new(&db, renamed()).down(1).await.unwrap();
        let options = DumpOptions::default();
        let text = db.dump_schema(&options).await.unwrap().render();
        let key = text
            .lines()
            .find(|l| l.contains("s.add_foreign_key"))
            .unwrap();
        assert!(!key.contains(".name("), "{key}");
    }
}

#[tokio::test]
async fn a_key_of_a_renamed_table_is_removed_and_restored() {
    for db in common::dbs("fk_remove").await {
        let migrator = Migrator::new(&db, removed());
        migrator.up().await.unwrap();
        assert!(names(&db).await.is_empty());
        migrator.down(1).await.unwrap();
        assert_eq!(names(&db).await.len(), 1);
    }
}

/// The database holds the key under a name the migrations do not know.
#[tokio::test]
async fn a_key_is_found_by_its_column_when_the_database_has_another_name() {
    let Some(db) = common::pg("fk_other_name").await else {
        return;
    };
    type Edit = fn(&mut Schema);
    let edits: [Edit; 4] = [
        |s| {
            s.remove_foreign_key("widgets", "authors")
                .column("author_id");
        },
        |s| {
            s.remove_foreign_key("widgets", "authors");
        },
        |s| {
            s.change_table_bulk("widgets", |t| {
                t.string("label").null();
                t.remove_foreign_key("authors");
            });
        },
        |s| {
            s.validate_foreign_key("widgets", "authors");
            s.remove_foreign_key("widgets", "authors");
        },
    ];
    for edit in edits {
        let before = Migrator::new(&db, renamed());
        before.up().await.unwrap();
        let name = names(&db).await[0].clone().unwrap();
        raw::execute(&format!(
            "ALTER TABLE widgets RENAME CONSTRAINT {name} TO \"Other \"\"key\""
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        let migrator = Migrator::new(&db, renamed().add(3, "edit", F(edit)));
        migrator.up().await.unwrap();
        assert!(names(&db).await.is_empty());
        raw::execute("DROP TABLE widgets, authors, schema_migrations")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}
