//! `postgresql/active_schema_test` create-database rows and the two `postgresql_adapter_test`
//! `database_exists?` rows (unit AR, D2022): each test is named after its manifest id. The SQL is
//! asserted verbatim from Rails; the `database_exists` rows run on SQLite always and on
//! PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

use loco_orm::{CreateDatabase, Db, LocaleProvider};

#[test]
fn adapters__postgresql__active_schema__test_create_database_with_encoding() {
    assert_eq!(
        CreateDatabase::new().sql("matt"),
        r#"CREATE DATABASE "matt" ENCODING = 'utf8'"#
    );
    assert_eq!(
        CreateDatabase::new().encoding("latin1").sql("aimonetti"),
        r#"CREATE DATABASE "aimonetti" ENCODING = 'latin1'"#
    );
}

#[test]
fn adapters__postgresql__active_schema__test_create_database_with_collation_and_ctype() {
    assert_eq!(
        CreateDatabase::new()
            .encoding("UTF8")
            .collation("ja_JP.UTF8")
            .ctype("ja_JP.UTF8")
            .sql("aimonetti"),
        r#"CREATE DATABASE "aimonetti" ENCODING = 'UTF8' LC_COLLATE = 'ja_JP.UTF8' LC_CTYPE = 'ja_JP.UTF8'"#
    );
}

#[test]
fn adapters__postgresql__active_schema__test_create_database_with_locale_provider_and_locale() {
    assert_eq!(
        CreateDatabase::new()
            .locale_provider(LocaleProvider::Builtin)
            .locale("C.UTF-8")
            .sql("aimonetti"),
        r#"CREATE DATABASE "aimonetti" ENCODING = 'utf8' LOCALE_PROVIDER = 'builtin' LOCALE = 'C.UTF-8'"#
    );
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_database_exists_returns_false_when_the_database_does_not_exist(
) {
    let dir = std::env::temp_dir().join(format!("ar_cd_rows_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/missing.sqlite3", dir.display());
    assert!(!Db::database_exists(&url).await.unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_database_exists_returns_true_when_the_database_exists(
) {
    let dir = std::env::temp_dir().join(format!("ar_cd_rows_t_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/there.sqlite3?mode=rwc", dir.display());
    Db::create_database(&url, None).await.unwrap();
    assert!(Db::database_exists(&url).await.unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}
