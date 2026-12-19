//! `adapters/postgresql/numbers_test.rb`: infinities and NaN read back, update, and
//! reassigning them is not a change. PostgreSQL only.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "bpn_numbers")]
pub struct Number {
    pub id: Id<Number>,
    pub single: Option<f32>,
    pub double: Option<f64>,
}

#[tokio::test]
async fn numbers() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS bpn_numbers")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE bpn_numbers (id bigserial PRIMARY KEY, single real, double double precision)",
    )
    .run()
    .on(&db)
    .await?;
    // test_values
    for sql in [
        "INSERT INTO bpn_numbers (id, single, double) VALUES (1, 123.456, 123456.789)",
        "INSERT INTO bpn_numbers (id, single, double) VALUES (2, '-Infinity', 'Infinity')",
        "INSERT INTO bpn_numbers (id, single, double) VALUES (3, 123.456, 'NaN')",
    ] {
        raw::execute(sql).run().on(&db).await?;
    }
    raw::execute("SELECT setval('bpn_numbers_id_seq', 3)")
        .run()
        .on(&db)
        .await?;
    let first = Number::find(1_i64).on(&db).await?;
    assert_eq!(
        (first.single, first.double),
        (Some(123.456), Some(123_456.789))
    );
    let second = Number::find(2_i64).on(&db).await?;
    assert_eq!(
        (second.single, second.double),
        (Some(f32::NEG_INFINITY), Some(f64::INFINITY))
    );
    assert!(Number::find(3_i64).on(&db).await?.double.unwrap().is_nan());

    // test_update
    let rec = Number::new()
        .set(Number::single, Some(123.456))
        .set(Number::double, Some(123_456.789))
        .create()
        .on(&db)
        .await?;
    let rec = rec
        .change()
        .set(Number::single, Some(789.012))
        .set(Number::double, Some(789_012.345))
        .update()
        .on(&db)
        .await?;
    let rec = Number::find(rec.id).on(&db).await?;
    assert_eq!((rec.single, rec.double), (Some(789.012), Some(789_012.345)));

    // reassigning infinity / NaN is not a change
    let inf = Number::new()
        .set(Number::single, Some(f32::INFINITY))
        .set(Number::double, Some(f64::NEG_INFINITY))
        .create()
        .on(&db)
        .await?;
    let inf = Number::find(inf.id).on(&db).await?;
    let c = inf
        .change()
        .set(Number::single, Some(f32::INFINITY))
        .set(Number::double, Some(f64::NEG_INFINITY));
    assert!(!c.has_changes_to_save());
    let nan = Number::new()
        .set(Number::single, Some(f32::NAN))
        .set(Number::double, Some(f64::NAN))
        .create()
        .on(&db)
        .await?;
    let nan = Number::find(nan.id).on(&db).await?;
    let c = nan
        .change()
        .set(Number::single, Some(f32::NAN))
        .set(Number::double, Some(f64::NAN));
    assert!(!c.has_changes_to_save(), "{:?}", c.changed().len());
    raw::execute("DROP TABLE bpn_numbers").run().on(&db).await?;
    Ok(())
}
