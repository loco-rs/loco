//! `sanitize_test.rb` (unit HY, D242): `sanitize_sql_like` is `loco_orm::sanitize_like` with Rails' default `\\`.

use loco_orm::sanitize_like;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn sanitize__test_sanitize_sql_like() {
    let _cx = Cx::new(&[]).await;
    // `Binary.sanitize_sql_like("100%")`.
    check("L74", &sanitize_like("100%", '\\'));
    check("L75", &sanitize_like("snake_cased_string", '\\'));
    check("L76", &sanitize_like("C:\\Programs\\MsPaint", '\\'));
    check("L77", &sanitize_like("normal string 42", '\\'));
}
