//! Range columns as the schema reflects them (unit EA, D1955): Rails'
//! `test_data_type_of_range_types`. PostgreSQL only; needs `ORM_PG_URL`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::reflect::PgKind as T;

#[tokio::test]
async fn data_type_of_range_types() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_range_schema: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS ea21_kinds")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE ea21_kinds (date_range daterange, num_range numrange, ts_range tsrange, \
         tstz_range tstzrange, int4_range int4range, int8_range int8range)",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let cols = db.schema().columns("ea21_kinds").await.unwrap();
    let ty = |n: &str| cols.iter().find(|c| c.name == n).unwrap().pg_kind();
    assert_eq!(ty("date_range"), Some(T::DateRange));
    assert_eq!(ty("num_range"), Some(T::NumRange));
    assert_eq!(ty("ts_range"), Some(T::TsRange));
    assert_eq!(ty("tstz_range"), Some(T::TsTzRange));
    assert_eq!(ty("int4_range"), Some(T::Int4Range));
    assert_eq!(ty("int8_range"), Some(T::Int8Range));
    raw::execute("DROP TABLE ea21_kinds")
        .run()
        .on(&db)
        .await
        .unwrap();
}
