//! A SQLite rebuild keeps what the database has on a table and no migration names: a column added by
//! hand, or one forgotten when an app was ported. Rails copies the table the database has.
#![allow(clippy::unwrap_used, reason = "test code")]

use loco_orm::migrate::{Collation, Migrations, Migrator, OnDelete, Schema};
use loco_orm::{raw, Db, Reflect as _};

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

/// What the table holds beyond its columns' names, in an order of its own.
async fn shape(db: &Db) -> Vec<String> {
    let schema = db.schema();
    let table = if schema.table_exists("goods").await.unwrap() {
        "goods"
    } else {
        "products"
    };
    let bare = |sql: &str| sql.replace(['"', '(', ')', ' '], "").to_lowercase();
    let mut out = Vec::new();
    for c in schema.columns(table).await.unwrap() {
        let default = c.default.map(|d| format!("{d:?}"));
        out.push(format!(
            "column {} {} {default:?} {:?}",
            c.name, c.sql_type, c.collation
        ));
    }
    for c in schema.check_constraints(table).await.unwrap() {
        out.push(format!("check {}", bare(&c.expression)));
    }
    for i in schema.indexes(table).await.unwrap() {
        out.push(format!(
            "index {} {:?} {:?} {} {:?}",
            i.name,
            i.columns,
            i.expressions.iter().map(|e| bare(e)).collect::<Vec<_>>(),
            i.unique,
            i.where_clause.map(|w| bare(&w))
        ));
    }
    for f in schema.foreign_keys(table).await.unwrap() {
        out.push(format!(
            "key {:?} {} {:?}",
            f.columns, f.to_table, f.on_delete
        ));
    }
    out.sort();
    out
}

fn rich(s: &mut Schema) {
    s.create_enum("mood", ["happy", "sad"]);
    s.create_table("shops", |t| {
        t.id();
    });
    s.create_table("products", |t| {
        t.id();
        t.string("name");
        t.string("code").null();
        t.bigint("shop_id").null();
        t.integer("size").default(1);
        t.string("spare").null();
        t.enum_text("state", ["draft", "live"]).default("draft");
        t.enum_native("mood", "mood").null();
        t.check_constraint("size_ok", "size < 90 AND length(name) > 0");
    });
    s.add_index("products", "name");
    s.add_index("products", "code").unique().where_("size > 5");
    s.add_index("products", Vec::<String>::new())
        .expression("lower(name)")
        .name("products_lower");
    s.add_foreign_key("products", "shops");
}

/// Changes whatever a rebuild copies, so that the database and the migrations have to agree on it.
fn changes() -> Vec<(&'static str, Step)> {
    vec![
        ("remove a check", |s| {
            s.remove_check_constraint("products", "size_ok", "size < 90 AND length(name) > 0");
        }),
        ("replace a check", |s| {
            s.remove_check_constraint("products", "size_ok", "size < 90 AND length(name) > 0");
            s.add_check_constraint("products", "size_ok", "size < 95");
        }),
        ("add a check that is a part of another", |s| {
            s.add_check_constraint("products", "part", "size < 9");
        }),
        ("rename a column of a check and an index", |s| {
            s.rename_column("products", "size", "width");
        }),
        ("rename a column of an expression", |s| {
            s.rename_column("products", "name", "title");
        }),
        ("rename a column of a key", |s| {
            s.rename_column("products", "shop_id", "store_id");
        }),
        ("rename a column with an enum", |s| {
            s.rename_column("products", "state", "stage");
            s.rename_column("products", "mood", "feeling");
        }),
        ("rename the table", |s| s.rename_table("products", "goods")),
        ("rename the other table", |s| {
            s.rename_table("shops", "stores")
        }),
        ("rename an index", |s| {
            s.rename_index("products", "products_lower", "products_low");
        }),
        ("replace an index by one of the same columns", |s| {
            s.remove_index("products", "code")
                .unique()
                .where_("size > 5");
            s.add_index("products", "code").unique().where_("size > 7");
        }),
        ("make an index unique", |s| {
            s.remove_index("products", "name");
            s.add_index("products", "name").unique();
        }),
        ("replace a key", |s| {
            s.remove_foreign_key("products", "shops");
            s.add_foreign_key("products", "shops")
                .on_delete(OnDelete::Cascade);
        }),
        ("remove a key", |s| {
            s.remove_foreign_key("products", "shops");
        }),
        ("change a default", |s| {
            s.change_column_default("products", "size", 1, 2);
        }),
        ("change a type and a collation", |s| {
            s.change_column("products", "spare", |c| {
                c.text().null().collation(Collation::NoCase);
            })
            .from(|c| {
                c.string().null();
            });
        }),
        ("rename an enum", |s| s.rename_enum("mood", "moods")),
        ("add a value to an enum", |s| {
            s.add_enum_value("mood", "calm")
        }),
        ("add and remove a unique column", |s| {
            s.add_column("products", "sku", |c| {
                c.string().null();
            });
            s.add_index("products", "sku").unique();
        }),
        ("remove a column", |s| {
            s.remove_column_with("products", "spare", |c| {
                c.string().null();
            });
        }),
    ]
}

/// A table with nothing made by hand is rebuilt as the migrations left it, up and down: what one of
/// them replaced is not taken for the database's own.
#[tokio::test]
async fn what_a_migration_replaced_does_not_come_back() {
    let mut wrong = Vec::new();
    for (what, change) in changes() {
        let rebuild: Step = if what == "rename the table" {
            |s| s.add_check_constraint("goods", "again", "id > 0")
        } else {
            |s| s.add_check_constraint("products", "again", "id > 0")
        };
        let db = common::sqlite().await;
        let base = || Migrations::new().add(1, "rich", F(rich));
        Migrator::new(&db, base()).up().await.unwrap();
        let first = shape(&db).await;
        let all = || {
            base()
                .add(2, "change", F(change))
                .add(3, "rebuild", F(rebuild))
        };
        let m = Migrator::new(&db, all());
        if let Err(e) = m.up_to(2).await {
            wrong.push(format!("{what}: change: {e}"));
            continue;
        }
        let changed = shape(&db).await;
        if what == "add a value to an enum" {
            // It has no way back.
            m.up().await.unwrap();
            let mut rebuilt = shape(&db).await;
            rebuilt.retain(|line| line != "check id>0");
            assert_eq!(rebuilt, changed);
            continue;
        }
        for round in 0..2 {
            if let Err(e) = m.up().await {
                wrong.push(format!("{what}: rebuild {round}: {e}"));
                break;
            }
            let mut rebuilt = shape(&db).await;
            rebuilt.retain(|line| line != "check id>0");
            if rebuilt != changed {
                wrong.push(format!(
                    "{what}: rebuilt {round}: {changed:#?} {rebuilt:#?}"
                ));
            }
            if let Err(e) = m.down(1).await {
                wrong.push(format!("{what}: undo rebuild: {e}"));
                break;
            }
            let undone = shape(&db).await;
            if undone != changed {
                wrong.push(format!("{what}: undone {round}: {changed:#?} {undone:#?}"));
            }
            if let Err(e) = m.down(1).await {
                wrong.push(format!("{what}: undo: {e}"));
                break;
            }
            let back = shape(&db).await;
            if back != first {
                wrong.push(format!("{what}: back {round}: {first:#?} {back:#?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What was made by hand is told from what a migration made by all of it, and goes when a migration
/// names it.
#[tokio::test]
async fn what_was_made_by_hand_is_told_apart() {
    let steps: [Step; 2] = [
        |s| {
            s.add_check_constraint("products", "again", "id > 0");
        },
        |s| {
            s.remove_check_constraint("products", "mine", "size < 9");
            s.remove_index_named("products", "mine_live");
            s.remove_column("products", "shelf");
        },
    ];
    for (n, step) in steps.into_iter().enumerate() {
        let db = common::sqlite().await;
        let base = || Migrations::new().add(1, "rich", F(rich));
        Migrator::new(&db, base()).up().await.unwrap();
        let first = shape(&db).await;
        // SQLite adds a check to a table only with a column.
        sql(
            &db,
            "ALTER TABLE products ADD COLUMN shelf integer CONSTRAINT mine CHECK (size < 9)",
        )
        .await;
        sql(
            &db,
            "CREATE UNIQUE INDEX mine_live ON products (code) WHERE state = 'live'",
        )
        .await;
        let by_hand = shape(&db).await;
        assert_eq!(by_hand.len(), first.len() + 3);
        let all = base().add(2, "step", UpOnly(step));
        Migrator::new(&db, all).up().await.unwrap();
        let mut now = shape(&db).await;
        now.retain(|line| line != "check id>0");
        assert_eq!(now, if n == 0 { by_hand } else { first });
    }
}
