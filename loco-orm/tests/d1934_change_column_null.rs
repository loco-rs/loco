//! D1934 (queue 114): PostgreSQL `change_column` without `null()` keeps the column's nullability, as Rails'
//! `change_column` changes it only when `null:` is given; `null()` and `not_null()` set it. On SQLite Rails
//! redefines the column from the given options alone (`sqlite3/schema_definitions.rb` `change_column`), so a bare
//! call makes it nullable (D2204): the SQLite half below.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::Reflect;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::{raw, Db};

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("d1934_t", |t| {
            t.id();
            t.string("a").null();
            t.string("b");
            t.string("c");
        });
    }
}

struct Change1;
impl Change for Change1 {
    fn change(&self, s: &mut Schema) {
        // no `null:`: PostgreSQL keeps what they have; SQLite rebuilds the column nullable (D2204)
        s.change_column("d1934_t", "a", |c| {
            c.text();
        });
        s.change_column("d1934_t", "b", |c| {
            c.text();
        });
        // explicit
        s.change_column("d1934_t", "c", |c| {
            c.text().null();
        });
    }
}

struct Change2;
impl Change for Change2 {
    fn change(&self, s: &mut Schema) {
        s.change_column("d1934_t", "a", |c| {
            c.text().not_null();
        });
    }
}

async fn nullability(db: &Db) -> Vec<(String, bool)> {
    let mut cols: Vec<(String, bool)> = db
        .schema()
        .columns("d1934_t")
        .await
        .unwrap()
        .into_iter()
        .filter(|c| !c.primary_key)
        .map(|c| (c.name, c.null))
        .collect();
    cols.sort();
    cols
}

#[tokio::test]
async fn change_column_leaves_nullability_unless_asked() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    Migrator::new(
        &db,
        Migrations::new()
            .add(1, "create", Create)
            .add(2, "change1", Change1)
            .add(3, "change2", Change2),
    )
    .up_to(2)
    .await
    .unwrap();
    assert_eq!(
        nullability(&db).await,
        [("a".into(), true), ("b".into(), true), ("c".into(), true)]
    );
    Migrator::new(
        &db,
        Migrations::new()
            .add(1, "create", Create)
            .add(2, "change1", Change1)
            .add(3, "change2", Change2),
    )
    .up()
    .await
    .unwrap();
    assert_eq!(
        nullability(&db).await,
        [("a".into(), false), ("b".into(), true), ("c".into(), true)]
    );
    // PostgreSQL: the null statement is sent for the columns that name it only.
    let plan = Migrator::new(&db, Migrations::new().add(2, "change1", Change1))
        .plan(
            loco_orm::migrate::Direction::Up,
            loco_orm::Dialect::Postgres,
        )
        .unwrap();
    let nulls: Vec<&String> = plan.iter().filter(|l| l.contains("NOT NULL")).collect();
    assert_eq!(nulls.len(), 1, "{plan:?}");
    assert!(
        nulls[0].contains("\"c\"") && nulls[0].contains("DROP NOT NULL"),
        "{nulls:?}"
    );
    let _ = raw::execute("SELECT 1");
}
