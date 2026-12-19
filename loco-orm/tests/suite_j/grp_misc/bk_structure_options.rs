//! Structure dump/load options and failures (unit BK, D890): Rails `postgresql_rake_test`
//! / `sqlite_rake_test` behaviours the ST round trip leaves out. SQLite always; PG with
//! `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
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
        raw::execute(ddl).run().on(&db).await.unwrap();
    }
    db.close().await;
}

#[tokio::test]
async fn sqlite_ignore_named_and_path_with_spaces() {
    let dir = scratch::nested(format!("bk_struct_{}", std::process::id()), "with space");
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
    let Ok(base) = crate::common::pg_server_url() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{}_bk_struct", base.trim_end_matches('/'));
    seed(&url).await;
    let dir = scratch::nested(format!("bk_pgstruct_{}", std::process::id()), "with space");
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
    assert!(err.contains("failed to execute"), "{err}");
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
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(&keep)
        .await
        .unwrap();
    assert!(Db::drop_database(&url).await.is_err());
    keep.close().await;
    assert!(Db::drop_database(&url).await.unwrap());
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn schema_lists_and_per_driver_flags() {
    let d = StructureDump::default().schemas_from("foo, bar,,");
    assert_eq!(d.schemas, ["foo", "bar"]);
    assert!(StructureDump::default()
        .schemas_from("all")
        .schemas
        .is_empty());
    assert!(StructureDump::default().schemas_from("").schemas.is_empty());
    let flags = || {
        vec![
            ("mysql2", vec!["--no-tablespaces".to_string()]),
            ("postgresql", vec!["--no-comments".to_string()]),
        ]
    };
    let pg = StructureDump::default().flags_by_driver("postgres://u@h/db", flags());
    assert_eq!(pg.extra_flags, ["--no-comments"]);
    let other = StructureDump::default().flags_by_driver("sqlite::memory:", flags());
    assert!(other.extra_flags.is_empty());
    let load = StructureLoad::default().flags_by_driver("postgres://u@h/db", flags());
    assert_eq!(load.extra_flags, ["--no-comments"]);
}

#[tokio::test]
async fn postgres_dump_schemas_from_a_search_path() {
    let Ok(base) = crate::common::pg_server_url() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{}_bk_schemas", base.trim_end_matches('/'));
    let _ = Db::drop_database(&url).await;
    Db::create_database(&url, None).await.unwrap();
    let db = Db::connect(&url).await.unwrap();
    for ddl in [
        "CREATE SCHEMA foo",
        "CREATE SCHEMA bar",
        "CREATE TABLE foo.in_foo (id integer)",
        "CREATE TABLE bar.in_bar (id integer)",
        "CREATE TABLE public.in_public (id integer)",
    ] {
        raw::execute(ddl).run().on(&db).await.unwrap();
    }
    db.close().await;
    let file = scratch::path(format!("bk_schemas_{}.sql", std::process::id()));
    let dump = |list: &'static str| {
        let (url, file) = (url.clone(), file.clone());
        async move {
            structure::dump(&url, &file, &StructureDump::default().schemas_from(list))
                .await
                .unwrap();
            std::fs::read_to_string(&file).unwrap()
        }
    };
    let some = dump("foo,bar").await;
    assert!(some.contains("in_foo") && some.contains("in_bar") && !some.contains("in_public"));
    let all = dump("all").await;
    assert!(all.contains("in_foo") && all.contains("in_bar") && all.contains("in_public"));
    let _ = std::fs::remove_file(&file);
    let _ = Db::drop_database(&url).await;
}
