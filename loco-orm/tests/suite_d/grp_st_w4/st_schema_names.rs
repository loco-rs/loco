//! D1405 / D1406: `change_column` with a default rolls back on PostgreSQL, and a derived check
//! or foreign key name follows a renamed table or column. Both dialects.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::common;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::raw;
use loco_orm::Db;
use loco_orm::Reflect as _;

struct M1;
impl Change for M1 {
    fn change(&self, s: &mut Schema) {
        s.create_table("st_cc", |t| {
            t.id();
            t.integer("n").default(5);
        });
    }
}

struct M2;
impl Change for M2 {
    fn change(&self, s: &mut Schema) {
        s.change_column("st_cc", "n", |c| {
            c.string();
            c.default("x");
        })
        .from(|c| {
            c.integer();
            c.default(5);
        })
        // PostgreSQL has no automatic text to integer cast, and Rails sends no `USING` unless one is
        // given (D2201): the revert says how.
        .using_back("CAST(n AS integer)");
    }
}

struct P;
impl Change for P {
    fn change(&self, s: &mut Schema) {
        s.create_table("st_par", |t| {
            t.id();
        });
        s.create_table("st_kid", |t| {
            t.id();
            t.integer("a").null();
            t.integer("par").null();
        });
        s.add_foreign_key("st_kid", "st_par").column("par");
        s.add_check_constraint("st_kid", "pos", "a >= 0");
    }
}

struct Ren;
impl Change for Ren {
    fn change(&self, s: &mut Schema) {
        s.rename_table("st_kid", "st_kid2");
        s.rename_column("st_kid2", "par", "owner");
    }
}

struct Drop;
impl Change for Drop {
    fn change(&self, s: &mut Schema) {
        s.remove_check_constraint("st_kid2", "pos", "a >= 0");
        s.remove_foreign_key("st_kid2", "st_par").column("owner");
    }
}

async fn cc_default_and_type(db: &Db) -> (String, String) {
    let t = db
        .schema()
        .all_tables()
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.name == "st_cc")
        .unwrap();
    let c = t.columns.iter().find(|c| c.name == "n").unwrap();
    (
        format!("{:?}", c.ty),
        c.default_text().unwrap_or_default().to_string(),
    )
}

async fn change_column_default_rolls_back(db: Db) {
    let m = Migrations::new().add(1, "m1", M1).add(2, "m2", M2);
    let migrator = Migrator::new(&db, m);
    migrator.up().await.unwrap();
    raw::execute("INSERT INTO st_cc (n) VALUES (7)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (ty_new, _) = cc_default_and_type(&db).await;
    assert!(!ty_new.to_lowercase().contains("int"), "{ty_new}");
    migrator.down(1).await.unwrap();
    let (ty, def) = cc_default_and_type(&db).await;
    assert!(ty.to_lowercase().contains("int"), "{ty}");
    assert!(def.contains('5'), "{def}");
    let rows: Vec<(String,)> = raw::query("SELECT CAST(n AS TEXT) FROM st_cc")
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows, vec![("7".to_owned(),)]);
}

async fn derived_names_follow_renames(db: Db) {
    let m = Migrations::new()
        .add(1, "p", P)
        .add(2, "ren", Ren)
        .add(3, "drop", Drop);
    let migrator = Migrator::new(&db, m);
    migrator.up().await.unwrap_or_else(|e| panic!("up: {e}"));
    migrator
        .down(2)
        .await
        .unwrap_or_else(|e| panic!("down: {e}"));
    migrator.up().await.unwrap_or_else(|e| panic!("re-up: {e}"));
    migrator
        .down(3)
        .await
        .unwrap_or_else(|e| panic!("down all: {e}"));
}

async fn check_name_after_rename(db: Db) {
    let m = Migrations::new().add(1, "p", P).add(2, "ren", Ren);
    Migrator::new(&db, m).up().await.unwrap();
    let t = db
        .schema()
        .all_tables()
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.name == "st_kid2")
        .unwrap();
    let names: Vec<String> = t.checks.iter().filter_map(|k| k.name.clone()).collect();
    assert!(names.iter().any(|n| n == "pos"), "{names:?}");
}

#[tokio::test]
async fn sqlite_change_column_default_rolls_back() {
    change_column_default_rolls_back(common::sqlite().await).await;
}
#[tokio::test]
async fn sqlite_derived_names_follow_renames() {
    derived_names_follow_renames(common::sqlite().await).await;
}
#[tokio::test]
async fn sqlite_check_name_after_rename() {
    check_name_after_rename(common::sqlite().await).await;
}
#[tokio::test]
async fn pg_change_column_default_rolls_back() {
    if let Some(db) = common::pg("st_cc1").await {
        change_column_default_rolls_back(db).await;
    }
}
#[tokio::test]
async fn pg_derived_names_follow_renames() {
    if let Some(db) = common::pg("st_cc2").await {
        derived_names_follow_renames(db).await;
    }
}
#[tokio::test]
async fn pg_check_name_after_rename() {
    if let Some(db) = common::pg("st_cc3").await {
        check_name_after_rename(db).await;
    }
}
