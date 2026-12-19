//! `adapters/postgresql/connection_test.rb`, the settings rows (D2725): `encoding`, `collation` and `ctype` each
//! read the database once, `client_min_messages` defaults to `warning`, and connection `options` apply.
use loco_orm::query_assertions::check_queries_count;
use loco_orm::raw;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

/// `assert_queries_count(1, include_schema: true) { assert_not_nil value }`: the statements sent, with the
/// expected one when the value is there.
async fn one_statement(
    db: &Db,
    read: impl std::future::Future<Output = loco_orm::Result<String>>,
) -> usize {
    let (value, verdict) = check_queries_count(Some(1), true, read).on(db).await;
    let sent = if verdict.is_ok() { 1 } else { 2 };
    sent + usize::from(value.is_err())
}

#[tokio::test]
async fn adapters__postgresql__connection__test_encoding() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check(
        "L27",
        &one_statement(cx.db(), cx.db().schema().encoding()).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_collation() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check(
        "L33",
        &one_statement(cx.db(), cx.db().schema().collation()).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_ctype() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check(
        "L39",
        &one_statement(cx.db(), cx.db().schema().ctype()).await,
    );
}

#[tokio::test]
async fn adapters__postgresql__connection__test_default_client_min_messages() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    check(
        "L45",
        &cx.db().schema().client_min_messages().await.unwrap(),
    );
}

/// `params[:options] = "-c geqo=off"`, then `show geqo`.
#[tokio::test]
async fn adapters__postgresql__connection__test_connection_options() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let base = std::env::var("ORM_PG_URL").unwrap_or_else(|_| panic!("ORM_PG_URL"));
    let sep = if base.contains('?') { '&' } else { '?' };
    let db = Db::connect(&format!("{base}{sep}options=-c%20geqo%3Doff"))
        .await
        .unwrap_or_else(|e| panic!("connect: {e}"));
    let geqo = raw::query::<(String,)>("show geqo")
        .first()
        .on(&db)
        .await
        .unwrap()
        .map(|r| r.0);
    check("L57", &geqo);
}
