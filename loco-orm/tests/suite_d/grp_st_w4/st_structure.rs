//! `structure::{dump, load, purge}`, `Db::charset`, `Db::collation` (unit ST, D1003):
//! Rails `sqlite_rake_test` / `postgresql_rake_test` structure and purge tasks, against a
//! real SQLite file and (with `ORM_PG_URL`) a real Postgres database.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::raw;
use loco_orm::structure::{self, IgnoreTable, StructureDump};
use loco_orm::Db;

#[test]
fn pg_dump_header_and_restrict_lines_are_removed() {
    let raw_dump = "\\restrict pbgv1pF8\n\n-- header comment\n\n-- more header comment\nstatement\n-- lower comment\n\\unrestrict pbgv1pF8\n\nother_statement\n";
    assert_eq!(
        structure::clean_pg_dump(raw_dump),
        "statement\n-- lower comment\nother_statement\n"
    );
}

async fn round_trip(url: &str, file: &std::path::Path) {
    let _ = Db::drop_database(url).await;
    assert!(Db::create_database(url, None).await.unwrap());
    let db = Db::connect(url).await.unwrap();
    for ddl in [
        "CREATE TABLE foo (id INTEGER PRIMARY KEY, name TEXT)",
        "CREATE TABLE bar (id INTEGER PRIMARY KEY)",
        "CREATE TABLE prefix_foo (id INTEGER PRIMARY KEY)",
    ] {
        let ddl = if url.starts_with("postgres") {
            ddl.replace("INTEGER PRIMARY KEY", "integer PRIMARY KEY")
        } else {
            ddl.to_owned()
        };
        raw::execute(&ddl).run().on(&db).await.unwrap();
    }
    assert!(!db.charset().await.unwrap().is_empty());
    assert_eq!(
        db.collation().await.unwrap().is_some(),
        url.starts_with("postgres")
    );
    db.close().await;

    let options = StructureDump {
        ignore_tables: vec![IgnoreTable::Prefix("prefix_".into())],
        ..StructureDump::default()
    };
    structure::dump(url, file, &options).await.unwrap();
    let text = std::fs::read_to_string(file).unwrap();
    assert!(
        text.contains("CREATE TABLE") && text.contains("foo"),
        "{text}"
    );
    assert!(text.contains("bar"), "{text}");
    assert!(!text.contains("prefix_foo"), "{text}");
    assert!(!text.starts_with("--"), "{text}");

    // Purge leaves the database empty; load brings the structure back.
    assert!(structure::purge(url).await.unwrap());
    let db = Db::connect(url).await.unwrap();
    let missing = raw::query::<(i64,)>("SELECT COUNT(*) FROM foo")
        .one()
        .on(&db)
        .await;
    assert!(missing.is_err());
    db.close().await;
    structure::load(url, file).await.unwrap();
    let db = Db::connect(url).await.unwrap();
    assert_eq!(
        raw::query::<(i64,)>("SELECT COUNT(*) FROM foo")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0,
        0
    );
    assert_eq!(
        raw::query::<(i64,)>("SELECT COUNT(*) FROM bar")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0,
        0
    );
    db.close().await;
    assert!(Db::drop_database(url).await.unwrap());
}

#[tokio::test]
async fn sqlite_structure_round_trip() {
    let dir = scratch::path(format!("st_structure_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}", dir.join("db/foo.sqlite3").display());
    round_trip(&url, &dir.join("structure.sql")).await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postgres_structure_round_trip() {
    let Ok(base) = crate::common::pg_server_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let (head, _) = base.rsplit_once('/').unwrap();
    let url = format!("{head}/orm_st_structure");
    let file = scratch::path(format!("st_structure_{}.sql", std::process::id()));
    round_trip(&url, &file).await;
    let _ = std::fs::remove_file(&file);
}
