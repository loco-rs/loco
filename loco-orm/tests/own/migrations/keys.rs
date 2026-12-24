//! Foreign keys whose name in the database is not the one their columns give.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::Reflect;
use loco_orm::{Db, Dialect};

use super::common::{pg, F};
use super::support::targets;
use super::{run, up};

fn library(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
    });
    s.create_table("shops", |t| {
        t.id();
    });
    s.create_table("books", |t| {
        t.id();
        t.bigint("author_id").null();
        t.bigint("editor_id").null();
        t.bigint("shop_id").null();
    });
}

/// The foreign keys of `books` by name.
async fn names(db: &Db) -> Vec<String> {
    let keys = db.schema().foreign_keys("books").await.unwrap();
    let mut names: Vec<_> = keys.into_iter().filter_map(|k| k.name).collect();
    names.sort();
    names.into_iter().map(|n| n.to_string()).collect()
}

/// Three keys, named by hand.
async fn named_by_hand(name: &str) -> Option<Db> {
    let db = pg(name).await?;
    up(&db, 1, library).await.unwrap();
    for (key, column, table) in [
        ("by_author", "author_id", "authors"),
        ("by_editor", "editor_id", "authors"),
        ("by_shop", "shop_id", "shops"),
    ] {
        run(&db, &format!("ALTER TABLE books ADD CONSTRAINT {key} FOREIGN KEY ({column}) REFERENCES {table} (id) NOT VALID")).await;
    }
    Some(db)
}

/// A key is removed by its column under the name it has.
#[tokio::test]
async fn a_key_named_by_hand_is_removed_by_its_column() {
    let Some(db) = named_by_hand("own_mg_hand_named").await else {
        return;
    };
    // The code knows the keys by the names their columns give.
    fn keys(s: &mut Schema) {
        library(s);
        s.add_foreign_key("books", "authors").column("author_id");
        s.add_foreign_key("books", "authors").column("editor_id");
        s.add_foreign_key("books", "shops").column("shop_id");
    }
    let then = |version, change: fn(&mut Schema)| {
        Migrations::new()
            .add(1, "change", F(keys))
            .add(version, "change", F(change))
    };
    let remove_editor = then(2, |s| {
        s.remove_foreign_key("books", "authors").column("editor_id");
    });
    Migrator::new(&db, remove_editor).up().await.unwrap();
    assert_eq!(names(&db).await, ["by_author", "by_shop"]);

    let bulk = then(3, |s| {
        s.change_table_bulk("books", |t| {
            t.remove_foreign_key("shops").column("shop_id");
            t.integer("pages").null();
        });
    });
    Migrator::new(&db, bulk).up().await.unwrap();
    assert_eq!(names(&db).await, ["by_author"]);
}

/// So is it validated.
#[tokio::test]
async fn a_key_named_by_hand_is_validated_by_its_column() {
    const LEFT: &str = "SELECT count(*) FROM pg_constraint WHERE NOT convalidated \
         AND conrelid = 'books'::regclass";
    let Some(db) = named_by_hand("own_mg_hand_valid").await else {
        return;
    };
    assert_eq!(super::number(&db, LEFT).await, 3);
    up(&db, 2, |s| {
        s.validate_foreign_key("books", "authors")
            .column("editor_id");
    })
    .await
    .unwrap();
    assert_eq!(super::number(&db, LEFT).await, 2);
    let by_editor = format!("{LEFT} AND conname = 'by_editor'");
    assert_eq!(super::number(&db, &by_editor).await, 0);
}

/// A key a migration removed comes back under the name it had, in a bulk change too.
#[tokio::test]
async fn a_removed_key_comes_back_under_its_name() {
    let Some(db) = pg("own_mg_key_back").await else {
        return;
    };
    fn keys(s: &mut Schema) {
        library(s);
        s.add_foreign_key("books", "authors")
            .column("author_id")
            .name("written_by");
        s.add_foreign_key("books", "shops")
            .column("shop_id")
            .name("sold_by");
    }
    fn gone(s: &mut Schema) {
        s.remove_foreign_key("books", "authors").column("author_id");
        s.change_table_bulk("books", |t| {
            t.remove_foreign_key("shops").column("shop_id");
            t.integer("pages").null();
        });
    }
    let both = Migrations::new()
        .add(1, "keys", F(keys))
        .add(2, "gone", F(gone));
    let migrator = Migrator::new(&db, both);
    migrator.up().await.unwrap();
    assert_eq!(names(&db).await, [""; 0]);
    migrator.down(1).await.unwrap();
    assert_eq!(names(&db).await, ["sold_by", "written_by"]);
    let plan = migrator.plan(Direction::Down, Dialect::Postgres).unwrap();
    let plan = plan.join("\n");
    let (undone, _) = plan.split_once("-- 1 keys").unwrap();
    assert!(undone.contains("\"written_by\""), "{undone}");
    assert!(undone.contains("\"sold_by\""), "{undone}");
}

/// `foreign_keys: false` on a connection: a migration adds no key, by itself or in a bulk change.
#[tokio::test]
async fn a_connection_without_foreign_keys_adds_none() {
    for options in targets("own_mg_no_keys").await {
        let db = Db::connect_with(options.foreign_keys(false)).await.unwrap();
        up(&db, 1, |s| {
            library(s);
            s.add_foreign_key("books", "authors");
            s.change_table_bulk("books", |t| {
                t.foreign_key("shops");
                t.integer("pages").null();
            });
        })
        .await
        .unwrap();
        assert_eq!(names(&db).await, [""; 0], "{:?}", db.dialect());
        assert!(db.schema().column_exists("books", "pages").await.unwrap());
        db.close().await;
    }
}

/// A key inferred from its table is that table's, whatever other keys stand before it.
#[tokio::test]
async fn an_inferred_key_is_one_to_its_own_table() {
    let Some(db) = pg("own_mg_inferred").await else {
        return;
    };
    up(&db, 1, library).await.unwrap();
    for (key, column, table) in [
        ("a_shop", "shop_id", "shops"),
        ("b_author", "author_id", "authors"),
    ] {
        run(&db, &format!("ALTER TABLE books ADD CONSTRAINT {key} FOREIGN KEY ({column}) REFERENCES {table} (id)")).await;
    }
    up(&db, 2, |s| _ = s.remove_foreign_key("books", "authors"))
        .await
        .unwrap();
    assert_eq!(names(&db).await, ["a_shop"]);
}

/// A unique or exclusion constraint named by hand is removed by what it is on.
#[tokio::test]
async fn a_constraint_named_by_hand_is_removed_by_what_it_is_on() {
    let Some(db) = pg("own_mg_constraints").await else {
        return;
    };
    up(&db, 1, library).await.unwrap();
    run(
        &db,
        "ALTER TABLE books ADD CONSTRAINT one_each UNIQUE (author_id)",
    )
    .await;
    run(
        &db,
        "ALTER TABLE books ADD CONSTRAINT no_two EXCLUDE (shop_id WITH =)",
    )
    .await;
    up(&db, 2, |s| {
        s.remove_unique_constraint("books", ["author_id"])
            .name("one_each");
        s.remove_exclusion_constraint("books", "shop_id WITH =")
            .name("no_two");
    })
    .await
    .unwrap();
    run(
        &db,
        "INSERT INTO books (author_id, shop_id) VALUES (NULL, 1), (NULL, 1)",
    )
    .await;
}
