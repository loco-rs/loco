//! `adapters/postgresql/prepared_statements_disabled_test.rb` (D3210): a select works with and
//! without binds on a pool opened with `prepared_statements: false`.
use super::xm_pg_support::connect_same_db;
use loco_orm::migrate::reflect::Reflect as _;
use loco_orm_conformance::fixtures::developers;
use loco_orm_conformance::models::Developer;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn adapters__postgresql__prepared_statements_disabled__test_select_query_works_even_when_prepared_statements_are_disabled(
) {
    if rails_skipped() {
        return;
    }
    // `fixtures :developers`, committed so the second pool sees them.
    let cx = Cx::isolated(&["developers"]).await;
    let db = connect_same_db(cx.db(), |o| o.prepared_statements(false)).await;
    check("L20", &db.prepared_statements_enabled());
    // `Developer.where(name: "David").last`: with binds.
    let david = Developer::query()
        .filter(Developer::name.eq("David"))
        .last()
        .on(&db)
        .await
        .unwrap();
    // Rails records the whole record (with its `ignored_columns` and a virtual `last_name`); the
    // port holds that it is David's row.
    check_held(
        "L24",
        &["assert_equal"],
        david.is_some_and(|d| {
            d.id == Id::new(developers::DAVID) && d.name.as_deref() == Some("David")
        }),
    );
    // `Developer.count`: without binds.
    check("L25", &Developer::query().count().on(&db).await.unwrap());
}
