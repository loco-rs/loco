//! `adapters/postgresql/active_schema_test.rb` (the `create_database` statements) and
//! `postgresql_adapter_test.rb` (`database_exists?`), unit XE (D2400). Rails' options hash is
//! the typed `CreateDatabase`; the statement is what `.sql(name)` renders.
use loco_orm::{CreateDatabase, Db, LocaleProvider};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapters__postgresql__active_schema__test_create_database_with_encoding() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L21", &CreateDatabase::new().sql("matt"));
    check(
        "L22",
        &CreateDatabase::new().encoding("latin1").sql("aimonetti"),
    );
    // `"encoding" => :latin1`: a string key is the same option.
    check(
        "L23",
        &CreateDatabase::new().encoding("latin1").sql("aimonetti"),
    );
}

#[tokio::test]
async fn adapters__postgresql__active_schema__test_create_database_with_collation_and_ctype() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let sql = CreateDatabase::new()
        .encoding("UTF8")
        .collation("ja_JP.UTF8")
        .ctype("ja_JP.UTF8")
        .sql("aimonetti");
    check("L27", &sql);
}

#[tokio::test]
async fn adapters__postgresql__active_schema__test_create_database_with_locale_provider_and_locale()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let sql = CreateDatabase::new()
        .locale_provider(LocaleProvider::Builtin)
        .locale("C.UTF-8")
        .sql("aimonetti");
    check("L31", &sql);
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_database_exists_returns_true_when_the_database_exists(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let url = std::env::var("ORM_PG_URL").unwrap();
    check("L185", &Db::database_exists(&url).await.unwrap());
}

#[tokio::test]
async fn adapters__postgresql__postgresql_adapter__test_database_exists_returns_false_when_the_database_does_not_exist(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let base = std::env::var("ORM_PG_URL").unwrap();
    let url = format!("{}_non_extant_database", base.trim_end_matches('/'));
    check("L179", &Db::database_exists(&url).await.unwrap());
}
