//! A SQLite rebuild of a table the migration catalog does not know (created by raw
//! SQL, or changed by `execute`) reflects the live table and rebuilds from that (SPEC 10.6).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::raw;
use loco_orm::Db;

use super::common;
use common::UpOnly;

type Step = fn(&mut loco_orm::migrate::Schema);

async fn sql(db: &Db, text: &str) {
    raw::execute(text).run().on(db).await.unwrap();
}

async fn migrate(db: &Db, f: Step) -> loco_orm::Result<()> {
    Migrator::new(db, Migrations::new().add(1, "m", UpOnly(f)))
        .up()
        .await
        .map(|_| ())
}

async fn table_sql(db: &Db, name: &str) -> String {
    raw::query::<(String,)>(&format!(
        "SELECT sql FROM sqlite_master WHERE name = '{name}'"
    ))
    .one()
    .on(db)
    .await
    .unwrap()
    .0
}

async fn count(db: &Db, q: &str) -> i64 {
    raw::query::<(i64,)>(q).one().on(db).await.unwrap().0
}

async fn seed(db: &Db) {
    sql(db, "PRAGMA foreign_keys = ON").await;
    sql(
        db,
        "CREATE TABLE owners (id integer PRIMARY KEY AUTOINCREMENT, name varchar(20) NOT NULL)",
    )
    .await;
    sql(
        db,
        "CREATE TABLE items (\
           id integer PRIMARY KEY AUTOINCREMENT, \
           code varchar(5) NOT NULL UNIQUE COLLATE NOCASE, \
           qty integer NOT NULL DEFAULT 3, \
           note text, \
           extra text, \
           owner_id integer NOT NULL REFERENCES owners(id) ON DELETE CASCADE, \
           CONSTRAINT qty_pos CHECK (qty >= 0), \
           UNIQUE (code, owner_id))",
    )
    .await;
    sql(db, "CREATE INDEX idx_items_qty_desc ON items (qty DESC)").await;
    sql(
        db,
        "CREATE INDEX idx_items_partial ON items (note) WHERE note IS NOT NULL",
    )
    .await;
    sql(db, "CREATE VIEW item_codes AS SELECT code FROM items").await;
    sql(db, "INSERT INTO owners (name) VALUES ('a')").await;
    // 9_000_000_000 would break a loco `loco_range_*` check on an Integer column.
    sql(db, "INSERT INTO items (code, qty, note, extra, owner_id) VALUES ('abcdefg', 9000000000, 'n', 'x', 1)").await;
}

#[tokio::test]
async fn raw_table_remove_column_keeps_everything() {
    let db = common::sqlite().await;
    seed(&db).await;
    migrate(&db, |s| s.remove_column("items", "extra"))
        .await
        .unwrap();

    assert_eq!(count(&db, "SELECT COUNT(*) FROM items").await, 1);
    assert_eq!(count(&db, "SELECT qty FROM items").await, 9_000_000_000);
    let t = table_sql(&db, "items").await;
    assert!(!t.contains("extra"), "{t}");
    assert!(t.contains("AUTOINCREMENT"), "{t}");
    assert!(t.contains("qty_pos"), "{t}");
    assert!(t.to_lowercase().contains("nocase"), "{t}");
    assert!(t.contains("ON DELETE CASCADE"), "{t}");
    assert!(
        !t.contains("loco_range_") && !t.contains("loco_len_"),
        "{t}"
    );
    // Indexes and the view survive.
    assert_eq!(
        count(
            &db,
            "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('idx_items_qty_desc','idx_items_partial','item_codes')"
        )
        .await,
        3
    );
    let partial = table_sql(&db, "idx_items_partial").await;
    assert!(partial.contains("WHERE"), "{partial}");
    // The unique on code (and the composite one) still bite.
    assert!(
        raw::execute("INSERT INTO items (code, qty, owner_id) VALUES ('ABCDEFG', 1, 1)")
            .run()
            .on(&db)
            .await
            .is_err()
    );
    // The CASCADE still works.
    sql(&db, "DELETE FROM owners").await;
    assert_eq!(count(&db, "SELECT COUNT(*) FROM items").await, 0);
}

#[tokio::test]
async fn raw_table_change_null_and_default() {
    let db = common::sqlite().await;
    seed(&db).await;
    migrate(&db, |s| {
        s.change_column_null("items", "note", false)
            .backfill("none".to_string());
    })
    .await
    .unwrap();
    let t = table_sql(&db, "items").await;
    assert!(t.contains("qty_pos") && t.contains("AUTOINCREMENT"), "{t}");
    assert_eq!(count(&db, "SELECT COUNT(*) FROM items").await, 1);
}

#[tokio::test]
async fn plan_stays_offline() {
    let db = common::sqlite().await;
    let m = Migrator::new(
        &db,
        Migrations::new().add(1, "m", UpOnly(|s| s.remove_column("items", "extra"))),
    );
    let e = m
        .plan(loco_orm::migrate::Direction::Up, loco_orm::Dialect::Sqlite)
        .unwrap_err();
    assert!(e.to_string().contains("Could not find table"), "{e}");
}

#[tokio::test]
async fn executed_table_is_adopted_live() {
    let db = common::sqlite().await;
    let r = Migrator::new(
        &db,
        Migrations::new()
            .add(
                1,
                "a",
                UpOnly(|s| {
                    s.execute("CREATE TABLE t (id integer PRIMARY KEY, a text, b text)");
                }),
            )
            .add(2, "b", UpOnly(|s| s.remove_column("t", "b"))),
    )
    .up()
    .await;
    r.unwrap();
    let t = table_sql(&db, "t").await;
    assert!(!t.contains(" b "), "{t}");
}

#[tokio::test]
async fn a_generated_column_is_rebuilt() {
    let db = common::sqlite().await;
    sql(
        &db,
        "CREATE TABLE g (a integer, b integer GENERATED ALWAYS AS (a * 2) VIRTUAL, c text)",
    )
    .await;
    sql(&db, "INSERT INTO g (a, c) VALUES (4, 'x')").await;
    migrate(&db, |s| s.remove_column("g", "c")).await.unwrap();
    let t = table_sql(&db, "g").await;
    assert!(t.contains("AS (a * 2) VIRTUAL"), "{t}");
    assert!(!t.contains("\"c\""), "{t}");
    let row = raw::query::<(i64,)>("SELECT b FROM g").one().on(&db).await;
    assert_eq!(row.unwrap().0, 8);
}
