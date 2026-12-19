//! D1825: datetime and timestamptz infinities, `"infinity"` string casts and infinite string/float
//! ranges (Rails `infinity_test.rb`). Date and float cases are in `d965_infinity`.
#![allow(clippy::unwrap_used, clippy::panic)]

use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "in_infs")]
pub struct Inf {
    pub id: Id<Inf>,
    pub at: Option<Infinitable<NaiveDateTime>>,
    pub at_tz: Option<Infinitable<Timestamp>>,
    pub f: Option<f64>,
}

#[test]
fn string_casts() {
    assert_eq!(
        "infinity".parse::<Infinitable<Date>>().unwrap(),
        Infinitable::Infinity
    );
    assert_eq!(
        "-Infinity".parse::<Infinitable<Date>>().unwrap(),
        Infinitable::NegInfinity
    );
    assert_eq!(
        "2024-02-03".parse::<Infinitable<Date>>().unwrap(),
        Infinitable::Finite("2024-02-03".parse().unwrap())
    );
    // The float column casts "Infinity" / "-Infinity" / "NaN" strings the same way.
    assert_eq!("Infinity".parse::<f64>().unwrap(), f64::INFINITY);
    assert_eq!("-Infinity".parse::<f64>().unwrap(), f64::NEG_INFINITY);
    assert!("NaN".parse::<f64>().unwrap().is_nan());
}

#[tokio::test]
async fn postgres_datetime_infinity() {
    let Ok(url) = crate::common::pg_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS in_infs")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE in_infs (id bigserial PRIMARY KEY, at timestamp, at_tz timestamptz, f float8)",
    )
    .run().on(&db)
    .await
    .unwrap();

    let a = Inf::new()
        .set(Inf::at, Some("infinity".parse().unwrap()))
        .set(Inf::at_tz, Some(Infinitable::NegInfinity))
        .create()
        .on(&db)
        .await
        .unwrap();
    let a = Inf::find(a.id).on(&db).await.unwrap();
    assert_eq!(a.at, Some(Infinitable::Infinity));
    assert_eq!(a.at_tz, Some(Infinitable::NegInfinity));

    let now = "2024-05-06T07:08:09".parse::<NaiveDateTime>().unwrap();
    let b = Inf::new()
        .set(Inf::at, Some(Infinitable::Finite(now)))
        .create()
        .on(&db)
        .await
        .unwrap();
    // where(at: "-infinity".."infinity") takes the finite row and the infinite one.
    let n = Inf::filter(Inf::at.between(Infinitable::NegInfinity, Infinitable::Infinity))
        .count()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 2);
    let _ = b;

    let n = Inf::query()
        .filter(Inf::at.is_not_null())
        .change()
        .set(Inf::at, Infinitable::<NaiveDateTime>::Infinity)
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(n, 2);
    let inf = Inf::query()
        .filter(Inf::at.eq(Infinitable::Infinity))
        .count()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(inf, 2);
    raw::execute("DROP TABLE in_infs")
        .run()
        .on(&db)
        .await
        .unwrap();
}
