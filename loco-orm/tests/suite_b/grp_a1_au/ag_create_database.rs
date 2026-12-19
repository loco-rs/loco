//! Typed `CREATE DATABASE` options (D1368): Rails `active_schema_test` /
//! `postgresql_rake_test` create-with-options rows. SQL text on every host; the live checks
//! need `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::{CreateDatabase, Db, LocaleProvider};

#[test]
fn default_encoding_is_utf8() {
    let sql = CreateDatabase::new().sql("aimonetti");
    assert_eq!(sql, r#"CREATE DATABASE "aimonetti" ENCODING = 'utf8'"#);
}

#[test]
fn encoding_collation_and_ctype() {
    let sql = CreateDatabase::new().encoding("latin1").sql("aimonetti");
    assert_eq!(sql, r#"CREATE DATABASE "aimonetti" ENCODING = 'latin1'"#);
    let sql = CreateDatabase::new()
        .collation("ja_JP.UTF8")
        .ctype("ja_JP.UTF8")
        .sql("aimonetti");
    assert_eq!(
        sql,
        r#"CREATE DATABASE "aimonetti" ENCODING = 'utf8' LC_COLLATE = 'ja_JP.UTF8' LC_CTYPE = 'ja_JP.UTF8'"#
    );
}

#[test]
fn locale_provider_template_owner_limits() {
    let opts = CreateDatabase::new()
        .owner("app")
        .template("template0")
        .locale_provider(LocaleProvider::Icu)
        .locale("en-US")
        .tablespace("fast")
        .connection_limit(5);
    assert_eq!(
        opts.sql("it's"),
        r#"CREATE DATABASE "it's" ENCODING = 'utf8' OWNER = "app" TEMPLATE = "template0" LOCALE_PROVIDER = 'icu' LOCALE = 'en-US' TABLESPACE = "fast" CONNECTION LIMIT = 5"#
    );
}

#[tokio::test]
async fn sqlite_ignores_options_and_resolves_relative_paths() {
    let dir = scratch::path(format!("ag_cd_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let url = format!("sqlite://{}/db/x.sqlite3", dir.display());
    let opts = CreateDatabase::new().collation("C");
    assert!(Db::create_database_with(&url, &opts).await.unwrap());
    assert!(!Db::create_database_with(&url, &opts).await.unwrap());
    assert!(Db::drop_database(&url).await.unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postgres_creates_with_typed_options() {
    let Ok(base) = crate::common::pg_server_url() else {
        eprintln!("skip postgres: ORM_PG_URL not set");
        return;
    };
    let url = format!("{}_ag_cd", base.trim_end_matches('/'));
    let _ = Db::drop_database(&url).await;
    let opts = CreateDatabase::new()
        .template("template0")
        .encoding("UTF8")
        .collation("C")
        .ctype("C");
    assert!(Db::create_database_with(&url, &opts).await.unwrap());
    assert!(!Db::create_database_with(&url, &opts).await.unwrap());
    let db = Db::connect(&url).await.unwrap();
    assert_eq!(db.charset().await.unwrap(), "UTF8");
    assert_eq!(db.collation().await.unwrap().as_deref(), Some("C"));
    db.close().await;
    assert!(Db::drop_database(&url).await.unwrap());

    // `locale_provider:` / `locale:` (an ICU `LOCALE` needs PostgreSQL 17; libc works on 16).
    let libc = CreateDatabase::new()
        .template("template0")
        .locale_provider(LocaleProvider::Libc)
        .locale("C");
    assert!(Db::create_database_with(&url, &libc).await.unwrap());
    assert!(Db::database_exists(&url).await.unwrap());
    let db = Db::connect(&url).await.unwrap();
    assert_eq!(db.collation().await.unwrap().as_deref(), Some("C"));
    db.close().await;
    assert!(Db::drop_database(&url).await.unwrap());
}
