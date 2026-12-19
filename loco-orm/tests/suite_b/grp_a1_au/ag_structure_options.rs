//! Structure dump/load options (unit AG, D1369): Rails `sqlite_rake_test` / `postgresql_rake_test`
//! `structure_dump` and `structure_load` rows — exact-name and prefix ignores, schemas, extra
//! flags, environment, failures and paths with spaces — against real SQLite and Postgres.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::raw;
use loco_orm::structure::{self, IgnoreTable, StructureDump, StructureLoad};
use loco_orm::{Db, Error};

fn dir(tag: &str) -> scratch::Scratch {
    let d = scratch::path(format!("ag_struct_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

async fn sqlite(tag: &str, ddl: &[&str]) -> (String, scratch::Scratch) {
    let d = dir(tag);
    let url = format!("sqlite://{}", d.join("a.sqlite3").display());
    Db::create_database(&url, None).await.unwrap();
    let db = Db::connect(&url).await.unwrap();
    for s in ddl {
        raw::execute(s).run().on(&db).await.unwrap();
    }
    db.close().await;
    (url, d)
}

#[tokio::test]
async fn sqlite_ignores_exact_names_and_prefixes() {
    let (url, d) = sqlite(
        "ignore",
        &[
            "CREATE TABLE foo (id INTEGER PRIMARY KEY)",
            "CREATE TABLE bar (id INTEGER PRIMARY KEY)",
            "CREATE TABLE bar_log (id INTEGER PRIMARY KEY)",
        ],
    )
    .await;
    let file = d.join("s.sql");
    let opts = StructureDump {
        ignore_tables: vec![IgnoreTable::Named("bar".into())],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &opts).await.unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("foo") && text.contains("bar_log"), "{text}");
    assert!(
        !text.contains("TABLE bar ") && !text.contains("TABLE \"bar\""),
        "{text}"
    );
    let opts = StructureDump {
        ignore_tables: vec![IgnoreTable::Prefix("bar".into())],
        ..StructureDump::default()
    };
    structure::dump(&url, &file, &opts).await.unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("foo") && !text.contains("bar"), "{text}");
    let _ = std::fs::remove_dir_all(d);
}

#[tokio::test]
async fn sqlite_paths_with_spaces_and_failures() {
    let (url, d) = sqlite("space", &["CREATE TABLE foo (id INTEGER PRIMARY KEY)"]).await;
    let spaced = d.join("with spaces/my structure.sql");
    std::fs::create_dir_all(spaced.parent().unwrap()).unwrap();
    structure::dump(&url, &spaced, &StructureDump::default())
        .await
        .unwrap();
    let fresh = format!("sqlite://{}", d.join("b.sqlite3").display());
    Db::create_database(&fresh, None).await.unwrap();
    structure::load(&fresh, &spaced).await.unwrap();
    let db = Db::connect(&fresh).await.unwrap();
    assert_eq!(
        raw::query::<(i64,)>("SELECT COUNT(*) FROM foo")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0,
        0
    );
    db.close().await;
    // A missing file and a broken statement are errors, not silent no-ops.
    assert!(structure::load(&fresh, &d.join("nope.sql")).await.is_err());
    std::fs::write(d.join("bad.sql"), "NOT SQL AT ALL;\n\n").unwrap();
    assert!(structure::load(&fresh, &d.join("bad.sql")).await.is_err());
    // A dump into a directory that does not exist fails.
    assert!(
        structure::dump(&url, &d.join("missing/x.sql"), &StructureDump::default())
            .await
            .is_err()
    );
    let _ = std::fs::remove_dir_all(d);
}

#[tokio::test]
async fn postgres_schemas_flags_env_and_failures() {
    let Ok(base) = crate::common::pg_server_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let (head, _) = base.rsplit_once('/').unwrap();
    let url = format!("{head}/orm_ag_structure");
    let _ = Db::drop_database(&url).await;
    Db::create_database(&url, None).await.unwrap();
    let db = Db::connect(&url).await.unwrap();
    for s in [
        "CREATE TABLE foo (id integer PRIMARY KEY)",
        "CREATE TABLE bar (id integer PRIMARY KEY)",
        "CREATE SCHEMA extra",
        "CREATE TABLE extra.baz (id integer PRIMARY KEY)",
    ] {
        raw::execute(s).run().on(&db).await.unwrap();
    }
    db.close().await;
    let d = dir("pg");
    let file = d.join("my structure.sql");

    let dump = |o: StructureDump| {
        let (url, file) = (url.clone(), file.clone());
        async move {
            structure::dump(&url, &file, &o)
                .await
                .map(|()| std::fs::read_to_string(&file).unwrap())
        }
    };
    // Default (Rails `dump_schemas: :all` with no schema_search_path): every schema, no header comments.
    let text = dump(StructureDump::default()).await.unwrap();
    assert!(
        text.contains("foo") && text.contains("bar") && text.contains("baz"),
        "{text}"
    );
    assert!(
        !text.starts_with("--") && !text.contains("\\restrict"),
        "{text}"
    );
    // `dump_schemas` as a list of names (pg_dump -n).
    let text = dump(StructureDump {
        schemas: vec!["public".into()],
        ..Default::default()
    })
    .await
    .unwrap();
    assert!(text.contains("foo") && !text.contains("baz"), "{text}");
    let text = dump(StructureDump {
        schemas: vec!["extra".into()],
        ..Default::default()
    })
    .await
    .unwrap();
    assert!(
        text.contains("baz") && !text.contains("TABLE public.foo"),
        "{text}"
    );
    // Extra flags reach pg_dump (`-T bar`), alongside the typed ignore.
    let text = dump(StructureDump {
        extra_flags: vec!["-T".into(), "bar".into()],
        ignore_tables: vec![IgnoreTable::Named("foo".into())],
        ..Default::default()
    })
    .await
    .unwrap();
    assert!(!text.contains("foo") && !text.contains("bar"), "{text}");
    // Environment reaches pg_dump: an invalid sslmode is refused by libpq, a valid one is not.
    let env = |v: &str| vec![("PGSSLMODE".to_owned(), v.to_owned())];
    let e = dump(StructureDump {
        env: env("bogus"),
        ..Default::default()
    })
    .await
    .unwrap_err();
    assert!(
        matches!(e, Error::Configuration(ref m) if m.contains("failed to execute")),
        "{e}"
    );
    dump(StructureDump {
        env: env("disable"),
        ..Default::default()
    })
    .await
    .unwrap();
    // A failing pg_dump: unknown flag.
    assert!(dump(StructureDump {
        extra_flags: vec!["--no-such-flag".into()],
        ..Default::default()
    })
    .await
    .is_err());

    // Load: environment and extra flags reach psql; failures are errors; spaces in the path are fine.
    dump(StructureDump::default()).await.unwrap();
    let load = |o: StructureLoad, f: std::path::PathBuf| {
        let url = url.clone();
        async move { structure::load_with(&url, &f, &o).await }
    };
    structure::purge(&url).await.unwrap();
    load(
        StructureLoad {
            env: env("disable"),
            ..Default::default()
        },
        file.clone(),
    )
    .await
    .unwrap();
    let e = load(
        StructureLoad {
            env: env("bogus"),
            ..Default::default()
        },
        file.clone(),
    )
    .await
    .unwrap_err();
    assert!(
        matches!(e, Error::Configuration(ref m) if m.contains("failed to load the structure")),
        "{e}"
    );
    assert!(load(
        StructureLoad {
            extra_flags: vec!["--no-such-flag".into()],
            ..Default::default()
        },
        file.clone()
    )
    .await
    .is_err());
    assert!(load(StructureLoad::default(), d.join("missing.sql"))
        .await
        .is_err());
    let _ = Db::drop_database(&url).await;
    let _ = std::fs::remove_dir_all(d);
}
