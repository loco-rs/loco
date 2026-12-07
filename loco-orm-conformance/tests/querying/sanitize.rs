//! `sanitize_test.rb` (unit HY, D242): `sanitize_sql_like` is `loco_orm::escape_like` (SPEC §4.9).

use loco_orm::escape_like;
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn sanitize__test_sanitize_sql_like() {
    let _cx = Cx::new(&[]).await;
    // `Binary.sanitize_sql_like("100%")`.
    check("L74", &escape_like("100%"));
    check("L75", &escape_like("snake_cased_string"));
    check("L76", &escape_like("C:\\Programs\\MsPaint"));
    check("L77", &escape_like("normal string 42"));
}
