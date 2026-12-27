//! A fixture load is one transaction, or a savepoint of the open one: `insert_fixtures_set` runs
//! in `transaction(requires_new: true)` (`abstract/database_statements.rb`).
use loco_orm::fixtures::{insert_fixtures_set, FixtureCache, FixtureFolder, Fixtures};
use loco_orm::prelude::*;
use serde_json::json;

use super::{run, statements, targets, File};

#[model(table_name = "fx_owners")]
struct Owner {
    id: Id<Owner>,
    name: String,
}

#[model(table_name = "fx_pets")]
struct Pet {
    id: Id<Pet>,
    name: String,
}

/// Each database with a row in `fx_owners` and one in `fx_pets`, which takes no name `bad`.
async fn dbs(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options).await.unwrap();
        for sql in [
            "CREATE TABLE fx_owners (id bigint PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE fx_pets (id bigint PRIMARY KEY, name text NOT NULL CHECK (name <> 'bad'))",
            "INSERT INTO fx_owners VALUES (1, 'old')",
            "INSERT INTO fx_pets VALUES (1, 'old')",
        ] {
            run(&db, sql).await;
        }
        out.push(db);
    }
    out
}

async fn names(on: &impl Executor) -> Vec<String> {
    let sql = "SELECT name FROM fx_owners UNION ALL SELECT name FROM fx_pets ORDER BY name";
    let rows = raw::query::<(String,)>(sql).all().on(on).await.unwrap();
    rows.into_iter().map(|(name,)| name).collect()
}

type Row = Vec<(String, serde_json::Value)>;

fn set(pet: &str) -> Vec<(&'static str, Vec<Row>)> {
    let row = |name: &str| {
        vec![
            ("id".to_owned(), json!(2)),
            ("name".to_owned(), json!(name)),
        ]
    };
    vec![("fx_owners", vec![row("new")]), ("fx_pets", vec![row(pet)])]
}

fn labelled(pet: &str) -> Fixtures {
    Fixtures::new()
        .table::<Owner>("a:\n  name: new\n")
        .unwrap()
        .table::<Pet>(&format!("b:\n  name: {pet}\n"))
        .unwrap()
}

#[tokio::test]
async fn a_failed_insert_puts_the_deleted_rows_back() {
    let tables = ["fx_owners", "fx_pets"];
    for db in dbs("own_fx_set").await {
        assert!(insert_fixtures_set(&db, &set("bad"), &tables)
            .await
            .is_err());
        assert_eq!(names(&db).await, ["old", "old"]);

        let log = statements(&db);
        insert_fixtures_set(&db, &set("new"), &tables)
            .await
            .unwrap();
        assert_eq!(names(&db).await, ["new", "new"]);
        assert_eq!((log.count("BEGIN"), log.count("COMMIT")), (1, 1));
    }
}

#[tokio::test]
async fn a_load_in_a_transaction_is_a_savepoint_of_it() {
    let tables = ["fx_owners", "fx_pets"];
    for db in dbs("own_fx_tx").await {
        let tx = db.begin().await.unwrap();
        run_in(&tx, "UPDATE fx_owners SET name = 'mine'").await;
        assert!(insert_fixtures_set(&tx, &set("bad"), &tables)
            .await
            .is_err());
        assert_eq!(names(&tx).await, ["mine", "old"]);
        assert!(labelled("bad").load().on(&tx).await.is_err());
        assert_eq!(names(&tx).await, ["mine", "old"]);
        insert_fixtures_set(&tx, &set("new"), &["fx_pets"])
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(names(&db).await, ["mine", "new", "new"]);
    }
}

async fn run_in(on: &impl Primary, sql: &str) {
    raw::execute(sql).run().on(on).await.unwrap();
}

#[tokio::test]
async fn a_failed_load_leaves_the_tables_as_they_were() {
    for db in dbs("own_fx_load").await {
        assert!(labelled("bad").load().on(&db).await.is_err());
        assert_eq!(names(&db).await, ["old", "old"]);

        // The cache empties the tables first, and does not take a failed set for a loaded one.
        let cache = FixtureCache::new();
        assert!(cache.load(&labelled("bad")).on(&db).await.is_err());
        assert_eq!(names(&db).await, ["old", "old"]);
        assert!(!cache.loaded(&labelled("bad")));
        assert_eq!(cache.load(&labelled("new")).on(&db).await.unwrap(), Some(2));
        assert_eq!(names(&db).await, ["new", "new"]);
    }
}

#[tokio::test]
async fn a_failed_folder_leaves_the_tables_as_they_were() {
    let dir = File::new("fx-folder");
    let dir = &dir.0;
    std::fs::write(dir.join("fx_owners.yml"), "a:\n  name: new\n").unwrap();
    for db in dbs("own_fx_folder").await {
        std::fs::write(dir.join("fx_pets.yml"), "b:\n  name: bad\n").unwrap();
        let folder = FixtureFolder::read(dir).unwrap();
        assert!(folder.load().on(&db).await.is_err());
        assert_eq!(names(&db).await, ["old", "old"]);
        std::fs::write(dir.join("fx_pets.yml"), "b:\n  name: new\n").unwrap();
        let folder = FixtureFolder::read(dir).unwrap();
        assert_eq!(folder.load().on(&db).await.unwrap(), 2);
        assert_eq!(names(&db).await, ["new", "new"]);
    }
}

#[tokio::test]
async fn a_failed_clear_takes_nothing_away() {
    for db in dbs("own_fx_clear").await {
        // `fx_pets` is emptied first; there is no `fx_owners`.
        run(&db, "ALTER TABLE fx_owners RENAME TO gone").await;
        assert!(labelled("new").clear().on(&db).await.is_err());
        run(&db, "ALTER TABLE gone RENAME TO fx_owners").await;
        assert_eq!(names(&db).await, ["old", "old"]);
    }
}

/// A NULL of a fixture set fits a column of any type.
#[tokio::test]
async fn a_null_in_a_fixture_set_has_no_type() {
    for options in targets("own_fx_null").await {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE fx_typed (id bigint, size integer, at date, ok boolean, need integer NOT NULL)").await;
        let row = |need: serde_json::Value| -> Row {
            let null = serde_json::Value::Null;
            [
                ("id", json!(1)),
                ("size", null.clone()),
                ("at", null.clone()),
                ("ok", null),
                ("need", need),
            ]
            .map(|(name, value)| (name.to_owned(), value))
            .to_vec()
        };
        insert_fixtures_set(
            &db,
            &[("fx_typed", vec![row(json!(1)), row(json!(2))])],
            &[],
        )
        .await
        .unwrap();
        // The one that may not be NULL is refused by the column, not for its type.
        let refused = insert_fixtures_set(&db, &[("fx_typed", vec![row(json!(null))])], &[]).await;
        assert!(
            matches!(refused, Err(loco_orm::Error::NotNullViolation(_))),
            "{refused:?}"
        );
        let rows = "SELECT count(*) FROM fx_typed WHERE size IS NULL AND at IS NULL AND ok IS NULL";
        let rows = raw::query::<(i64,)>(rows).one().on(&db).await.unwrap();
        assert_eq!(rows.0, 2);
        db.close().await;
    }
}
