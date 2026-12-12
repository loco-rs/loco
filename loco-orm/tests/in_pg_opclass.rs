//! PostgreSQL index operator classes (Rails `schema_test` / `index_test` opclass rows, D1827):
//! `.opclass("col", "class")` renders after the column, reflects back from `pg_opclass`
//! (default classes are not reported), and is written by the schema dump.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DumpOptions, Migrations, Migrator};
use loco_orm::reflect::Reflect;

#[tokio::test]
async fn postgres_index_opclass_roundtrip() {
    let Some(db) = common::pg("in_opclass").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "opc",
            F(|s: &mut Schema| {
                s.create_table("things", |t| {
                    t.string("name");
                    t.string("note");
                });
                s.add_index("things", ["name"])
                    .name("idx_things_name")
                    .opclass("name", "text_pattern_ops");
                s.add_index("things", ["note"]).name("idx_things_note");
            }),
        ),
    )
    .timestamped_migrations(false)
    .up()
    .await
    .unwrap();

    let idx = db.schema().indexes("things").await.unwrap();
    let name = idx.iter().find(|i| i.name == "idx_things_name").unwrap();
    assert_eq!(
        name.opclass,
        vec![("name".to_owned(), "text_pattern_ops".to_owned())]
    );
    let note = idx.iter().find(|i| i.name == "idx_things_note").unwrap();
    assert!(note.opclass.is_empty(), "default classes are not reported");

    let dump = db
        .dump_schema(&DumpOptions::new().only(&["things"]))
        .await
        .unwrap()
        .to_string();
    assert!(
        dump.contains(r#".opclass("name", "text_pattern_ops")"#),
        "{dump}"
    );
}

#[tokio::test]
async fn sqlite_ignores_opclass() {
    let db = loco_orm::Db::connect("sqlite::memory:").await.unwrap();
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "opc",
            F(|s: &mut Schema| {
                s.create_table("things", |t| {
                    t.string("name");
                });
                s.add_index("things", ["name"])
                    .name("idx_things_name")
                    .opclass("name", "text_pattern_ops");
            }),
        ),
    )
    .timestamped_migrations(false)
    .up()
    .await
    .unwrap();
    assert!(db
        .schema()
        .index_name_exists("things", "idx_things_name")
        .await
        .unwrap());
}
