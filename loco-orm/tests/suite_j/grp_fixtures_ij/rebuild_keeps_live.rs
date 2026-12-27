//! A SQLite rebuild keeps what the database has on a table and no migration names: a column added by
//! hand, or one forgotten when an app was ported. Rails copies the table the database has.
#![allow(clippy::unwrap_used, reason = "test code")]

use loco_orm::migrate::{Migrations, Migrator, Schema};
use loco_orm::{raw, Db};

use super::common::{self, UpOnly, F};

async fn sql(db: &Db, text: &str) {
    raw::execute(text).run().on(db).await.unwrap();
}

async fn one(db: &Db, text: &str) -> String {
    let (value,): (String,) = raw::query(text).one().on(db).await.unwrap();
    value
}

fn products(s: &mut Schema) {
    s.create_table("shops", |t| {
        t.id();
    });
    s.create_table("products", |t| {
        t.id();
        t.string("name");
        t.text("description").null();
        t.bigint("shop_id").null();
        t.enum_text("state", ["draft", "live"]).default("draft");
    });
    s.add_index("products", "name");
}

/// The migrated table, with a column, two indexes, a key and a check of the database's own.
async fn by_hand() -> Db {
    let db = common::sqlite().await;
    first(&db).up().await.unwrap();
    for text in [
        "ALTER TABLE products ADD COLUMN shelf text DEFAULT 'top' CHECK (shelf <> '')",
        "ALTER TABLE products ADD COLUMN \"Owner\" integer REFERENCES shops (id) ON DELETE SET NULL",
        "CREATE UNIQUE INDEX products_shelf ON products (shelf)",
        "CREATE INDEX products_lower ON products (lower(name)) WHERE shelf IS NOT NULL",
        "INSERT INTO shops (id) VALUES (3)",
        "INSERT INTO products (name, description, shelf, \"Owner\") VALUES ('a', 'd', 'A7', 3)",
    ] {
        sql(&db, text).await;
    }
    db
}

fn first(db: &Db) -> Migrator<'_> {
    Migrator::new(db, Migrations::new().add(1, "products", F(products)))
}

async fn kept(db: &Db) {
    let row = "SELECT name || shelf || \"Owner\" FROM products";
    assert_eq!(one(db, row).await, "aA73");
    let indexes = "SELECT group_concat(name) FROM (SELECT name FROM sqlite_master \
                   WHERE type = 'index' AND sql IS NOT NULL ORDER BY name)";
    assert_eq!(
        one(db, indexes).await,
        "index_products_on_name,products_lower,products_shelf"
    );
    let table = one(db, "SELECT sql FROM sqlite_master WHERE name = 'products'").await;
    assert!(table.contains("DEFAULT 'top'"), "{table}");
    let empty = raw::execute("INSERT INTO products (name, shelf) VALUES ('b', '')");
    assert!(empty.run().on(db).await.is_err(), "{table}");
    // The states are checked once, as before.
    assert_eq!(table.matches("'draft', 'live'").count(), 1, "{table}");
    sql(db, "PRAGMA foreign_keys = ON").await;
    sql(db, "DELETE FROM shops").await;
    let owner = "SELECT coalesce(\"Owner\", 'none') FROM products";
    assert_eq!(one(db, owner).await, "none");
}

type Step = fn(&mut Schema);

#[tokio::test]
async fn every_rebuild_keeps_what_the_migrations_do_not_name() {
    let steps: [Step; 5] = [
        |s| s.remove_column("products", "description"),
        |s| {
            s.change_column_null("products", "description", true);
        },
        |s| {
            s.add_foreign_key("products", "shops");
        },
        |s| {
            s.add_check_constraint("products", "short", "length(name) < 9");
        },
        |s| {
            s.remove_column("products", "description");
            s.change_column_null("products", "name", true);
        },
    ];
    for step in steps {
        let db = by_hand().await;
        let all = Migrations::new()
            .add(1, "products", F(products))
            .add(2, "step", UpOnly(step));
        Migrator::new(&db, all).up().await.unwrap();
        kept(&db).await;
    }
}

#[tokio::test]
async fn a_rollback_keeps_it_too() {
    let db = by_hand().await;
    let all = Migrations::new().add(1, "products", F(products)).add(
        2,
        "size",
        F(|s| {
            s.add_column("products", "size", |c| {
                c.string().null();
            });
        }),
    );
    let migrator = Migrator::new(&db, all);
    migrator.up().await.unwrap();
    migrator.down(1).await.unwrap();
    kept(&db).await;
}
