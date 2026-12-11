//! `bind_parameter_test.rb`, `unprepared_statement { .. }` (unit XB, D2146): `Db::unprepared_statement`
//! runs a future whose statements are not prepared (values written into the SQL); scopes nest.
#![allow(non_snake_case)]

use loco_orm_conformance::models::Author;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn bind_parameter__test_nested_unprepared_statements() {
    let cx = Cx::new(&[]).await;
    let db = cx.db();
    check("L175", &db.prepared_statements_enabled());
    db.unprepared_statement(async {
        check("L178", &!db.prepared_statements_enabled());
        db.unprepared_statement(async {
            check("L181", &!db.prepared_statements_enabled());
        })
        .await;
        check("L184", &!db.prepared_statements_enabled());
    })
    .await;
    check("L187", &db.prepared_statements_enabled());
}
