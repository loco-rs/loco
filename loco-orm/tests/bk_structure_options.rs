//! Structure dump/load options and failures (unit BK, D890): Rails `postgresql_rake_test`
//! / `sqlite_rake_test` behaviours the ST round trip leaves out. SQLite always; PG with
//! `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::raw;
use loco_orm::structure::{self, IgnoreTable, StructureDump, StructureLoad};
use loco_orm::Db;

async fn seed(url: &str) {
    let _ = Db::drop_database(url).await;
    Db::create_database(url, None).await.unwrap();
    let db = Db::connect(url).await.unwrap();
    for ddl in [
        "CREATE TABLE keep (id integer PRIMARY KEY)",
        "CREATE TABLE skip_me (id integer PRIMARY KEY)",
        "CREATE TABLE skip_too (id integer PRIMARY KEY)",
    ] {
        raw::execute(ddl).run(&db).await.unwrap();
    }
    db.close().await;
}

#[tokio::test]
async fn sqlite_ignore_named_and_path_with_spaces() {
    let dir = std::env::temp_dir().join(format!("bk_struct_{}/with space", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/a.sqlite3", dir.display());
    seed(&url).await;
    let file = dir.join("structure file.sql");
    let options = StructureDump {
        ignore_tables: vec![IgnoreTable::Named("skip_me".into())],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &options).await.unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("keep") && text.contains("skip_too"), "{text}");
    assert!(!text.contains("skip_me"), "{text}");
    // Loading a missing file and a broken file both fail, with no panic.
    assert!(structure::load(&url, &dir.join("missing.sql"))
        .await
        .is_err());
    std::fs::write(&file, "CREATE TABLE ;\n\n").unwrap();
    assert!(structure::load_with(&url, &file, &StructureLoad::default())
        .await
        .is_err());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[tokio::test]
async fn postgres_dump_options_and_failures() {
    let Ok(base) = std::env::var("ORM_PG_URL") else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{}_bk_struct", base.trim_end_matches('/'));
    seed(&url).await;
    let dir = std::env::temp_dir().join(format!("bk_pgstruct_{}/with space", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("structure.sql");

    let options = StructureDump {
        ignore_tables: vec![IgnoreTable::Prefix("skip_".into())],
        extra_flags: vec!["--no-comments".into()],
        env: vec![("PGSSLMODE".into(), "disable".into())],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &options).await.unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("keep") && !text.contains("skip_"), "{text}");

    // `-n` restricts to a schema that holds nothing of ours.
    let other = StructureDump {
        schemas: vec!["pg_catalog".into()],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &other).await.unwrap();
    assert!(!std::fs::read_to_string(&file).unwrap().contains("keep"));

    // Failed dump (database gone) and failed load report the tool's complaint.
    let gone = format!("{}_bk_struct_gone", base.trim_end_matches('/'));
    let err = structure::dump(&gone, &file, &StructureDump::default())
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("failed to dump the structure"), "{err}");
    std::fs::write(&file, "CREATE TABLE ;\n").unwrap();
    let err = structure::load_with(
        &url,
        &file,
        &StructureLoad {
            env: vec![("PGSSLMODE".into(), "disable".into())],
            ..StructureLoad::default()
        },
    )
    .await
    .unwrap_err()
    .to_string();
    assert!(err.contains("failed to load the structure"), "{err}");

    // Dropping while another session is connected is refused (55006), as in Rails; it
    // works once that session is closed.
    let keep = Db::connect(&url).await.unwrap();
    raw::query::<(i64,)>("SELECT 1").one(&keep).await.unwrap();
    assert!(Db::drop_database(&url).await.is_err());
    keep.close().await;
    assert!(Db::drop_database(&url).await.unwrap());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}
