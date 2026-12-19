//! Structure dump/load: schema selection and per-driver flags (unit ST, D1414), the
//! `postgresql_rake_test` rows on `schema_search_path`, `dump_schemas` and hash-valued flags.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::raw;
use loco_orm::structure::{self, StructureDump, StructureLoad};
use loco_orm::{Db, Dialect};

async fn seed(url: &str) {
    let _ = Db::drop_database(url).await;
    Db::create_database(url, None).await.unwrap();
    let db = Db::connect(url).await.unwrap();
    raw::execute("CREATE TABLE keep (id integer PRIMARY KEY)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db.close().await;
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[tokio::test]
async fn sqlite_ignores_driver_flags() {
    let dir = scratch::path(format!("st_flags_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/a.sqlite3?mode=rwc", dir.display());
    seed(&url).await;
    let file = dir.join("s.sql");
    // Flags keyed by another driver (and PG-only schema options) do nothing on SQLite.
    let options = StructureDump {
        driver_flags: vec![(Dialect::Postgres, vec!["--no-such-flag".into()])],
        search_path: vec!["other".into()],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &options).await.unwrap();
    assert!(read(&file).contains("keep"));
    let load = StructureLoad {
        driver_flags: vec![(Dialect::Postgres, vec!["--no-such-flag".into()])],
        ..StructureLoad::default()
    };
    let _ = Db::drop_database(&url).await;
    Db::create_database(&url, None).await.unwrap();
    structure::load_with(&url, &file, &load).await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postgres_schema_selection_and_driver_flags() {
    let Ok(base) = crate::common::pg_server_url() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{}_st_flags", base.trim_end_matches('/'));
    seed(&url).await;
    let dir = scratch::path(format!("st_pgflags_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("s.sql");

    // schema_search_path alone selects the schemas; one without our table dumps nothing of it.
    let by_path = StructureDump {
        search_path: vec!["pg_catalog".into()],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &by_path).await.unwrap();
    assert!(!read(&file).contains("keep"));
    // An explicit schema list wins over the search path.
    let explicit = StructureDump {
        schemas: vec!["public".into()],
        search_path: vec!["pg_catalog".into()],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &explicit).await.unwrap();
    assert!(read(&file).contains("keep"));
    // `dump_schemas: :all` ignores both.
    let all = StructureDump {
        all_schemas: true,
        search_path: vec!["pg_catalog".into()],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &all).await.unwrap();
    assert!(read(&file).contains("keep"));

    // Flags keyed by the driver in use are passed to pg_dump; another driver's are not.
    let other = StructureDump {
        driver_flags: vec![(Dialect::Sqlite, vec!["--no-such-flag".into()])],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &other).await.unwrap();
    let correct = StructureDump {
        driver_flags: vec![(Dialect::Postgres, vec!["--no-such-flag".into()])],
        ..StructureDump::default()
    };
    let err = structure::dump(&url, &file, &correct)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("failed to execute"), "{err}");
    let comments = StructureDump {
        driver_flags: vec![(Dialect::Postgres, vec!["--no-comments".into()])],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &comments).await.unwrap();

    // The same for load.
    let other = StructureLoad {
        driver_flags: vec![(Dialect::Sqlite, vec!["--no-such-flag".into()])],
        ..StructureLoad::default()
    };
    let _ = Db::drop_database(&url).await;
    Db::create_database(&url, None).await.unwrap();
    structure::load_with(&url, &file, &other).await.unwrap();
    let correct = StructureLoad {
        driver_flags: vec![(Dialect::Postgres, vec!["--no-such-flag".into()])],
        ..StructureLoad::default()
    };
    let err = structure::load_with(&url, &file, &correct)
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("failed to load the structure"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
