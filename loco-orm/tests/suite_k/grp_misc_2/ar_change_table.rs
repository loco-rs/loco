//! D2010: the `change_table` block's reversible removals, `t.remove_timestamps` and
//! `t.remove_references` / `t.remove_belongs_to` (Rails `Table#remove_timestamps`,
//! `Table#remove_references`). They run, and revert, on SQLite and PostgreSQL.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::{dbs, two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrator};
use loco_orm::{Db, Dialect, Reflect};

fn base(s: &mut Schema) {
    s.create_table("users", |t| {
        t.id();
    });
    s.create_table("posts", |t| {
        t.id();
        t.string("title").null();
        t.references("user_id", "users").foreign_key(true);
        t.timestamps();
    });
}

fn strip(s: &mut Schema) {
    s.change_table("posts", |t| {
        t.remove_timestamps();
        t.remove_reference("user_id", "users").foreign_key(true);
    });
}

async fn columns(db: &Db) -> Vec<String> {
    db.schema()
        .columns("posts")
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect()
}

#[tokio::test]
async fn remove_timestamps_and_references_plan_in_rails_order() {
    let db = common::sqlite().await;
    let plan = Migrator::new(&db, two(F(base), F(strip)))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap();
    let removals: Vec<&String> = plan.iter().filter(|l| l.contains("DROP")).collect();
    let at = |needle: &str| {
        removals
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no `{needle}` in {removals:?}"))
    };
    // `remove_columns :updated_at, :created_at`; the reference goes foreign key,
    // index, column.
    assert!(at("\"updated_at\"") < at("\"created_at\""), "{removals:?}");
    assert!(at("CONSTRAINT") < at("\"user_id\""), "{removals:?}");
}

#[tokio::test]
async fn remove_timestamps_and_references_run_and_revert() {
    for db in dbs("ar_change_table").await {
        let m = Migrator::new(&db, two(F(base), F(strip)));
        m.up_to(1).await.unwrap();
        let before = columns(&db).await;
        assert!(before.contains(&"created_at".to_owned()), "{before:?}");
        assert!(before.contains(&"user_id".to_owned()), "{before:?}");
        m.up().await.unwrap();
        assert_eq!(columns(&db).await, ["id", "title"], "{:?}", db.dialect());
        m.down_to(1).await.unwrap();
        let mut back = columns(&db).await;
        back.sort();
        let mut want = before;
        want.sort();
        assert_eq!(back, want, "{:?}", db.dialect());
    }
}

fn strict(s: &mut Schema) {
    s.change_table("posts", |t| t.remove("nope"));
}

/// Rails' own answer to `if_exists` / `if_not_exists` in a `change_table` block: a
/// conditional clause, `t.remove(..) if t.column_exists?(..)`.
fn guarded(s: &mut Schema) {
    s.change_table("posts", |t| {
        if t.column_exists("nope") {
            t.remove("nope");
        }
        if t.column_exists("title") {
            t.remove("title");
        }
        if !t.column_exists("slug") {
            t.string("slug").null();
        }
    });
}

#[tokio::test]
async fn conditional_clause_guards_a_change_table_block() {
    for db in dbs("ar_change_table_guard").await {
        let m = Migrator::new(&db, two(F(base), F(guarded)));
        m.up_to(1).await.unwrap();
        // `nope` is not there, `title` is: no error, and `title` goes.
        m.up().await.unwrap();
        let cols = columns(&db).await;
        assert!(!cols.contains(&"title".to_owned()), "{cols:?}");
        assert!(cols.contains(&"slug".to_owned()), "{cols:?}");
        // Without the conditional, removing a missing column fails (below).
    }
    for db in dbs("ar_change_table_strict").await {
        // SQLite rebuilds the table, which does not look at what it drops (Rails:
        // `assert_nothing_raised` on SQLite3Adapter, migration_test L283; D1829).
        if db.dialect() != loco_orm::Dialect::Postgres {
            continue;
        }
        Migrator::new(&db, two(F(base), F(strict)))
            .up_to(1)
            .await
            .unwrap();
        let r = Migrator::new(&db, two(F(base), F(strict))).up().await;
        assert!(r.is_err(), "{:?} {:?}", db.dialect(), columns(&db).await);
    }
}

fn index_if_not_exists(s: &mut Schema) {
    s.change_table("posts", |t| {
        t.index("title").if_not_exists();
    });
}

fn remove_index_if_exists(s: &mut Schema) {
    s.change_table("posts", |t| {
        t.remove_index("title").if_exists();
    });
}

fn foreign_key_if_not_exists(s: &mut Schema) {
    s.change_table("posts", |t| {
        t.foreign_key("users").if_not_exists();
    });
}

fn reference_if_not_exists(s: &mut Schema) {
    s.change_table("posts", |t| {
        t.references("editor_id", "users").if_not_exists();
    });
}

fn remove_reference_if_exists(s: &mut Schema) {
    s.change_table("posts", |t| {
        t.remove_reference("user_id", "users").if_exists();
    });
}

/// Rails `Table#index`, `#references`, `#remove_references`, `#foreign_key`,
/// `#remove_index` (`schema_definitions.rb`) call `raise_on_if_exist_options`: the
/// options are an `ArgumentError` inside `change_table` ("Option `if_not_exists` will be
/// ignored"), while `Schema::add_index(..).if_not_exists()` and friends keep them.
#[tokio::test]
#[allow(clippy::type_complexity)]
async fn change_table_refuses_if_exists_options_like_rails() {
    let cases: [(&str, fn(&mut Schema), &str); 5] = [
        ("index", index_if_not_exists, "if_not_exists"),
        ("remove_index", remove_index_if_exists, "if_exists"),
        ("foreign_key", foreign_key_if_not_exists, "if_not_exists"),
        ("references", reference_if_not_exists, "if_not_exists"),
        ("remove_references", remove_reference_if_exists, "if_exists"),
    ];
    for (what, step, option) in cases {
        for db in dbs("ar_change_table_refuse").await {
            let err = Migrator::new(&db, two(F(base), F(step)))
                .up()
                .await
                .expect_err(what)
                .to_string();
            assert!(
                err.contains(&format!("Option {option} will be ignored")),
                "{what} {:?}: {err}",
                db.dialect()
            );
        }
    }
}

fn three(s: &mut Schema) {
    s.create_table("things", |t| {
        t.id();
        t.integer("a");
        t.integer("b");
    });
    s.add_index("things", ["a", "b"]).unique();
    s.add_index("things", ["b"]).name("ix_b_only");
    s.add_index("things", ["a"])
        .name("ix_a_where_b")
        .where_("b > 0");
    s.add_index("things", "a")
        .name("ix_expr_b")
        .expression("(b + 1)");
}

fn drop_b(s: &mut Schema) {
    s.remove_column("things", "b");
}

/// SQLite `remove_column` rebuilds the table; Rails' `copy_table_indexes`
/// (sqlite3_adapter.rb:683-705) keeps an index on the columns that are left, under its
/// old name and still unique, and drops one with none left. A partial or expression index
/// that reads the dropped column cannot survive the rebuild and goes too (D1835).
#[tokio::test]
async fn sqlite_remove_column_narrows_indexes_like_rails() {
    for db in dbs("ar_change_table_narrow").await {
        let m = Migrator::new(&db, two(F(three), F(drop_b)));
        m.up().await.unwrap();
        let mut names: Vec<(String, bool)> = db
            .schema()
            .indexes("things")
            .await
            .unwrap()
            .into_iter()
            .map(|i| (i.name, i.unique))
            .collect();
        names.sort();
        if db.dialect() == Dialect::Sqlite {
            assert_eq!(
                names,
                [("index_things_on_a_and_b".to_owned(), true)],
                "{names:?}"
            );
        } else {
            assert!(names.is_empty(), "{names:?}");
        }
    }
}
