//! `db:create` / `db:drop` options: Rails `postgresql_rake_test` /
//! `sqlite_rake_test`. SQLite always; Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::Db;

#[tokio::test]
async fn sqlite_create_drop_exists() {
    let dir = scratch::path(format!("st_tasks_{}", std::process::id()));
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
    let Ok(base) = crate::common::pg_server_url() else {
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

#[test]
fn create_options_render_like_rails() {
    use loco_orm::CreateOptions;
    assert_eq!(CreateOptions::default().render(), "ENCODING='UTF8'");
    let enc = CreateOptions {
        encoding: Some("LATIN1".into()),
        ..CreateOptions::default()
    };
    assert_eq!(enc.render(), "ENCODING='LATIN1'");
    let coll = CreateOptions {
        collation: Some("C".into()),
        ctype: Some("C".into()),
        ..CreateOptions::default()
    };
    assert_eq!(
        coll.render(),
        "ENCODING='UTF8' TEMPLATE=\"template0\" LC_COLLATE='C' LC_CTYPE='C'"
    );
    let icu = CreateOptions {
        locale_provider: Some("icu".into()),
        locale: Some("en-US".into()),
        ..CreateOptions::default()
    };
    assert_eq!(
        icu.render(),
        "ENCODING='UTF8' TEMPLATE=\"template0\" LOCALE_PROVIDER='icu' LOCALE='en-US'"
    );
}

#[tokio::test]
async fn postgres_create_database_options_typed_options() {
    use loco_orm::{CreateOptions, Db};
    let Ok(base) = crate::common::pg_server_url() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{}_st_typed", base.trim_end_matches('/'));
    let _ = Db::drop_database(&url).await;
    let options = CreateOptions {
        collation: Some("C".into()),
        ctype: Some("C".into()),
        ..CreateOptions::default()
    };
    assert!(Db::create_database_options(&url, &options).await.unwrap());
    assert!(!Db::create_database_options(&url, &options).await.unwrap());
    let db = Db::connect(&url).await.unwrap();
    assert_eq!(db.collation().await.unwrap().as_deref(), Some("C"));
    assert_eq!(db.charset().await.unwrap(), "UTF8");
    db.close().await;
    assert!(Db::drop_database(&url).await.unwrap());
}

/// Two processes that find no database both create it: the server refuses the
/// second with 42P04, or with the unique index of `pg_database`.
#[tokio::test]
async fn postgres_create_database_at_the_same_time() {
    let Ok(base) = crate::common::pg_server_url() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{}_st_race", base.trim_end_matches('/'));
    for _ in 0..5 {
        let _ = Db::drop_database(&url).await;
        let racing = (0..6).map(|_| {
            let url = url.clone();
            tokio::spawn(async move { Db::create_database(&url, None).await })
        });
        let mut created = 0;
        for one in racing.collect::<Vec<_>>() {
            created += usize::from(one.await.unwrap().unwrap());
        }
        assert_eq!(created, 1);
    }
    assert!(Db::drop_database(&url).await.unwrap());
}
