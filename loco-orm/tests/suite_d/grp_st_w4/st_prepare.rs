//! `Migrator::prepare`: Rails `db:prepare`. It never drops anything: a schema is loaded only into
//! an empty database, and only the migrations it names are recorded. Both dialects.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::common::{self, F};

use std::sync::{Arc, Mutex};

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Event, Migrations, Migrator};
use loco_orm::{raw, Db, Dialect, Error};

const FIRST: i64 = 20_240_101_000_000;
const SECOND: i64 = 20_240_102_000_000;
const THIRD: i64 = 20_240_103_000_000;

fn authors(s: &mut Schema) {
    s.create_table("pr_authors", |t| {
        t.id();
        t.string("name");
    });
}

fn books(s: &mut Schema) {
    s.create_table("pr_books", |t| {
        t.id();
        t.string("title");
    });
}

fn nicknames(s: &mut Schema) {
    s.add_column("pr_authors", "nickname", |c| {
        c.string().null();
    });
}

/// The dump written after the first two migrations.
fn schema(s: &mut Schema) {
    s.versions([FIRST, SECOND]);
    authors(s);
    books(s);
}

fn versionless(s: &mut Schema) {
    authors(s);
    books(s);
}

fn migrations() -> Migrations {
    Migrations::new()
        .add(FIRST, "create_authors", F(authors))
        .add(SECOND, "create_books", F(books))
        .add(THIRD, "add_nicknames", F(nicknames))
}

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

async fn count(db: &Db, table: &str) -> Option<i64> {
    raw::query::<(i64,)>(&format!("SELECT COUNT(*) FROM {table}"))
        .one()
        .on(db)
        .await
        .ok()
        .map(|r| r.0)
}

fn versions(applied: &[loco_orm::migrate::Applied]) -> Vec<i64> {
    applied.iter().map(|a| a.version).collect()
}

/// Tables, but no `schema_migrations` or an empty one: refused, and every row is still there.
async fn refuses_a_database_without_versions(db: Db) {
    let migrator = Migrator::new(&db, migrations());
    migrator.up().await.unwrap();
    run(&db, "INSERT INTO pr_authors (name) VALUES ('Ann')").await;

    for sql in [
        "DELETE FROM schema_migrations",
        "DROP TABLE schema_migrations",
    ] {
        run(&db, sql).await;
        for schema in [Some(schema as fn(&mut Schema)), None] {
            let error = migrator.prepare(schema, &[]).await.unwrap_err();
            let Error::UnrecordedDatabase { tables, .. } = &error else {
                panic!("{error:?}");
            };
            assert_eq!(tables, &["pr_authors", "pr_books"]);
            assert!(error.to_string().contains("pr_authors"), "{error}");
            assert_eq!(count(&db, "pr_authors").await, Some(1), "after {sql}");
        }
    }
}

/// A view alone is something to lose too; a table the caller owns is not.
async fn an_own_table_does_not_count(db: Db) {
    run(&db, "CREATE TABLE pr_queue (id INTEGER)").await;
    run(&db, "INSERT INTO pr_queue VALUES (1)").await;
    let migrator = Migrator::new(&db, migrations());
    let prepared = migrator.prepare(Some(schema), &["pr_queue"]).await.unwrap();
    assert!(prepared.first && prepared.loaded);
    assert_eq!(count(&db, "pr_queue").await, Some(1));
}

/// The dump is older than the code: what it lacks runs.
async fn loads_the_schema_then_runs_the_rest(db: Db) {
    let migrator = Migrator::new(&db, migrations());
    let prepared = migrator.prepare(Some(schema), &[]).await.unwrap();
    assert!(prepared.first && prepared.loaded);
    assert_eq!(versions(&prepared.applied), [THIRD]);
    run(
        &db,
        "INSERT INTO pr_authors (name, nickname) VALUES ('Ann', 'A')",
    )
    .await;

    // Again: nothing to do, nothing lost.
    let prepared = migrator.prepare(Some(schema), &[]).await.unwrap();
    assert!(!prepared.first && !prepared.loaded && prepared.applied.is_empty());
    assert_eq!(count(&db, "pr_authors").await, Some(1));
}

/// A dump of an older code records what it names, and `db schema load` too.
async fn load_records_only_what_the_schema_names(db: Db) {
    let migrator = Migrator::new(&db, migrations());
    migrator.load_schema(schema).await.unwrap();
    let pending: Vec<_> = migrator
        .status()
        .await
        .unwrap()
        .into_iter()
        .filter(|s| s.applied_at.is_none())
        .map(|s| s.version)
        .collect();
    assert_eq!(pending, [THIRD]);
}

/// Without versions nothing says what is left to run, so nothing is done.
async fn refuses_a_schema_without_versions(db: Db) {
    let migrator = Migrator::new(&db, migrations());
    let error = migrator.prepare(Some(versionless), &[]).await.unwrap_err();
    assert!(error.to_string().contains("s.versions("), "{error}");
    assert_eq!(count(&db, "pr_authors").await, None);
}

async fn runs_the_pending_migrations(db: Db) {
    Migrator::new(
        &db,
        Migrations::new().add(FIRST, "create_authors", F(authors)),
    )
    .up()
    .await
    .unwrap();
    run(&db, "INSERT INTO pr_authors (name) VALUES ('Ann')").await;
    let migrator = Migrator::new(&db, migrations());
    let prepared = migrator.prepare(Some(schema), &[]).await.unwrap();
    assert!(!prepared.first && !prepared.loaded);
    assert_eq!(versions(&prepared.applied), [SECOND, THIRD]);
    assert_eq!(count(&db, "pr_authors").await, Some(1));
}

/// The database is ahead of the code: each unknown migration is named, by `up` as by `prepare`.
async fn names_unknown_versions(db: Db) {
    Migrator::new(&db, migrations()).up().await.unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let old = Migrations::new().add(FIRST, "create_authors", F(authors));
    let migrator = Migrator::new(&db, old).on_event(move |event| {
        if let Event::MigrationUnknown { version, name } = event {
            sink.lock().unwrap().push((*version, name.clone()));
        }
    });
    let expected = [
        (SECOND, "create_books".to_owned()),
        (THIRD, "add_nicknames".to_owned()),
    ];
    migrator.prepare(None, &[]).await.unwrap();
    assert_eq!(std::mem::take(&mut *seen.lock().unwrap()), expected);
    migrator.up().await.unwrap();
    assert_eq!(*seen.lock().unwrap(), expected);
}

fn every_kind_of_object(s: &mut Schema) {
    s.create_table("pr_base", |t| {
        t.id();
        t.string("name");
    });
    s.create_view("pr_view", "SELECT id FROM pr_base");
    s.create_view("pr_a_view", "SELECT id FROM pr_view");
    s.on(Dialect::Postgres, |s| {
        s.create_enum("pr_enum", ["a"]);
        s.create_type("pr_type", [("a", loco_orm::migrate::ColType::Integer)]);
        s.create_domain("pr_domain", loco_orm::migrate::ColType::Integer);
        s.create_range_type("pr_range", loco_orm::migrate::ColType::Double, None, None);
        s.create_materialized_view("pr_matview", "SELECT id FROM pr_view");
        s.execute("CREATE SEQUENCE pr_seq");
        s.execute("CREATE FUNCTION pr_f(a pr_type) RETURNS int LANGUAGE sql AS 'SELECT 1'");
        s.execute("CREATE PROCEDURE pr_p() LANGUAGE sql AS 'SELECT 1'");
        s.execute("CREATE AGGREGATE pr_sum(int) (sfunc = int4pl, stype = int)");
        s.execute("CREATE TABLE pr_typed (a pr_domain, b pr_type, c pr_enum, d pr_range)");
    });
}

/// `reset` leaves nothing behind, so the migrations run again.
async fn reset_drops_every_kind_of_object(db: Db) {
    let all = Migrations::new().add(FIRST, "everything", F(every_kind_of_object));
    let migrator = Migrator::new(&db, all);
    migrator.up().await.unwrap();
    for _ in 0..2 {
        assert_eq!(versions(&migrator.reset().await.unwrap()), [FIRST]);
    }
}

macro_rules! both {
    ($($name:ident $schema:literal),* $(,)?) => {
        mod sqlite {
            $(#[tokio::test]
            async fn $name() {
                super::$name(super::common::sqlite().await).await;
            })*
        }
        mod pg {
            $(#[tokio::test]
            async fn $name() {
                if let Some(db) = super::common::pg($schema).await {
                    super::$name(db).await;
                }
            })*
        }
    };
}

both! {
    refuses_a_database_without_versions "st_pr1",
    an_own_table_does_not_count "st_pr2",
    loads_the_schema_then_runs_the_rest "st_pr3",
    load_records_only_what_the_schema_names "st_pr4",
    refuses_a_schema_without_versions "st_pr5",
    runs_the_pending_migrations "st_pr6",
    names_unknown_versions "st_pr7",
    reset_drops_every_kind_of_object "st_pr8",
}
