//! `db:create` / `db:drop` options (unit ST, D1005): Rails `postgresql_rake_test` /
//! `sqlite_rake_test`. SQLite always; Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::Db;

#[tokio::test]
async fn sqlite_create_drop_exists() {
    let dir = std::env::temp_dir().join(format!("st_tasks_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let url = format!("sqlite://{}/x/y.sqlite3", dir.display());
    assert!(!Db::database_exists(&url).await.unwrap());
    assert!(Db::create_database(&url, None).await.unwrap());
    assert!(!Db::create_database(&url, None).await.unwrap());
    assert!(Db::database_exists(&url).await.unwrap());
    assert!(Db::drop_database(&url).await.unwrap());
    assert!(!Db::drop_database(&url).await.unwrap());
    let db = Db::connect("sqlite::memory:").await.unwrap();
    assert!(db
        .charset()
        .await
        .unwrap()
        .to_uppercase()
        .starts_with("UTF"));
    assert_eq!(db.collation().await.unwrap(), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postgres_create_with_encoding_and_collation() {
    let Ok(base) = std::env::var("ORM_PG_URL") else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{}_st_tasks", base.trim_end_matches('/'));
    let _ = Db::drop_database(&url).await;
    assert!(Db::create_database(
        &url,
        Some("ENCODING='UTF8' TEMPLATE=template0 LC_COLLATE='C' LC_CTYPE='C'")
    )
    .await
    .unwrap());
    let db = Db::connect(&url).await.unwrap();
    assert_eq!(db.charset().await.unwrap(), "UTF8");
    assert_eq!(db.collation().await.unwrap().as_deref(), Some("C"));
    db.close().await;
    assert!(Db::database_exists(&url).await.unwrap());
    assert!(Db::drop_database(&url).await.unwrap());
    assert!(!Db::drop_database(&url).await.unwrap());
    assert!(!Db::database_exists(&url).await.unwrap());
}
