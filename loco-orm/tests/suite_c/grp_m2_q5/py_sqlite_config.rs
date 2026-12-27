//! SQLite connection configuration: Rails `sqlite3_adapter_test` and
//! `sqlite3_create_folder_test` rows as typed `ConnectOptions`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::time::Duration;

use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, Error};

fn dir(name: &str) -> scratch::Scratch {
    let d = scratch::path(format!("py_sqlite_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// `PRAGMA name` as text: SQLite returns the value as an integer or as text by pragma.
async fn value(db: &Db, name: &str) -> String {
    let sql = format!("PRAGMA {name}");
    raw::query::<(String,)>(&sql).one().on(db).await.unwrap().0
}

async fn file_db(
    name: &str,
    opts: impl FnOnce(ConnectOptions) -> ConnectOptions,
) -> (Db, std::path::PathBuf) {
    let d = dir(name);
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join("db.sqlite3");
    let url = format!("sqlite://{}", path.display());
    (
        Db::connect_with(opts(ConnectOptions::new(url)))
            .await
            .unwrap(),
        path,
    )
}

#[tokio::test]
async fn default_pragmas_for_a_file_database() {
    let (db, _) = file_db("defaults", |o| o).await;
    assert_eq!(value(&db, "foreign_keys").await, "1");
    assert_eq!(value(&db, "journal_mode").await, "wal");
    assert_eq!(value(&db, "synchronous").await, "1");
    assert_eq!(value(&db, "journal_size_limit").await, "67108864");
    assert_eq!(value(&db, "mmap_size").await, "134217728");
    assert_eq!(value(&db, "cache_size").await, "2000");
}

#[tokio::test]
async fn pragmas_override_the_defaults() {
    let (db, _) = file_db("override", |o| {
        o.pragma("foreign_keys", "0")
            .pragma("journal_mode", "delete")
            .pragma("synchronous", "2")
            .pragma("journal_size_limit", "100")
            .pragma("mmap_size", "1000")
            .pragma("cache_size", "1000")
    })
    .await;
    assert_eq!(value(&db, "foreign_keys").await, "0");
    assert_eq!(value(&db, "journal_mode").await, "delete");
    assert_eq!(value(&db, "synchronous").await, "2");
    assert_eq!(value(&db, "journal_size_limit").await, "100");
    assert_eq!(value(&db, "mmap_size").await, "1000");
    assert_eq!(value(&db, "cache_size").await, "1000");
}

#[tokio::test]
async fn a_new_pragma_is_applied_and_an_invalid_one_is_a_configuration_error() {
    let (db, _) = file_db("new", |o| o.pragma("temp_store", "2")).await;
    assert_eq!(value(&db, "temp_store").await, "2");
    let err = Db::connect_with(ConnectOptions::new("sqlite::memory:").pragma("x; DROP", "1"))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Configuration(_)), "{err:?}");
}

#[tokio::test]
async fn encoding_is_utf8_and_in_memory_connects() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    assert_eq!(value(&db, "encoding").await, "UTF-8");
    let (db, _) = file_db("enc", |o| o).await;
    assert_eq!(value(&db, "encoding").await, "UTF-8");
}

#[tokio::test]
async fn no_lock_timeout_connects() {
    let (db, _) = file_db("timeout", |o| o.lock_timeout(None)).await;
    assert_eq!(value(&db, "foreign_keys").await, "1");
    let (db, _) = file_db("timeout2", |o| {
        o.lock_timeout(Some(Duration::from_millis(1500)))
    })
    .await;
    assert_eq!(value(&db, "busy_timeout").await, "1500");
}

#[tokio::test]
async fn missing_parent_directories_are_created() {
    let root = dir("mkdir");
    let path = root.join("a").join("b").join("db.sqlite3");
    assert!(!root.exists());
    let db = Db::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    assert!(path.exists());
    drop(db);
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn an_uncreatable_directory_is_a_configuration_error() {
    let root = dir("blocked");
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("file");
    std::fs::write(&file, b"x").unwrap();
    let url = format!("sqlite://{}/sub/db.sqlite3", file.display());
    let err = Db::connect(&url).await.unwrap_err();
    let named = format!("{}/sub/db.sqlite3", file.display());
    assert!(
        matches!(&err, Error::DatabaseFile { path, .. } if *path == named),
        "{err:?}"
    );
}

#[tokio::test]
async fn database_exists() {
    let root = dir("exists");
    let path = root.join("db.sqlite3");
    let url = format!("sqlite://{}", path.display());
    let opts = ConnectOptions::new(url.clone());
    assert!(!opts.database_exists().unwrap());
    let _db = Db::connect(&url).await.unwrap();
    assert!(opts.database_exists().unwrap());
    assert!(ConnectOptions::new("sqlite::memory:")
        .database_exists()
        .unwrap());
}

#[tokio::test]
async fn shared_cache_is_recorded() {
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").shared_cache(true))
        .await
        .unwrap();
    assert!(db.shared_cache());
    let db = Db::connect("sqlite::memory:").await.unwrap();
    assert!(!db.shared_cache());
}

#[tokio::test]
async fn shared_cache_and_database_exists_are_unsupported_on_postgres() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let err = Db::connect_with(ConnectOptions::new(url.clone()).shared_cache(true))
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
    assert!(matches!(
        ConnectOptions::new(url).database_exists(),
        Err(Error::Unsupported { .. })
    ));
}

#[tokio::test]
async fn strict_strings_reject_double_quoted_literals() {
    // Default: SQLite reads "nosuchcolumn" as a string (Rails strict: false).
    let (db, _) = file_db("dqs_off", |o| o).await;
    assert_eq!(
        raw::query::<(String,)>(r#"SELECT "nosuchcolumn""#)
            .one()
            .on(&db)
            .await
            .unwrap()
            .0,
        "nosuchcolumn"
    );
    // strict: true, on every connection of the pool.
    let (db, _) = file_db("dqs_on", |o| o.strict_strings(true).max_connections(3)).await;
    for _ in 0..6 {
        let e = raw::query::<(String,)>(r#"SELECT "nosuchcolumn""#)
            .one()
            .on(&db)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("no such column"), "{e}");
        // single-quoted literals and real identifiers are untouched
        assert_eq!(
            raw::query::<(String,)>("SELECT 'ok'")
                .one()
                .on(&db)
                .await
                .unwrap()
                .0,
            "ok"
        );
    }
}
