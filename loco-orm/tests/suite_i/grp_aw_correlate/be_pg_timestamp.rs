//! Rails `PostgresqlTimestampTest` (D1985): `load_infinity_and_beyond`, `save_infinity_and_beyond`,
//! `bc_timestamp`, `bc_timestamp_leap_year`, `bc_timestamp_year_zero`. Expectations are Rails'.
//! `d965_infinity` covers dates and floats; this covers `timestamp` and `timestamptz` columns.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "bpt_devs")]
pub struct Dev {
    pub id: Id<Dev>,
    pub name: String,
    pub naive_at: Option<Infinitable<NaiveDateTime>>,
    pub tz_at: Option<Infinitable<Timestamp>>,
}

const fn utc(y: i32, m: u32, d: u32) -> Timestamp {
    chrono::NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap()
        .and_utc()
}

#[tokio::test]
async fn timestamp_infinity_and_bc() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_pg_timestamp: ORM_PG_URL is not set; skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS bpt_devs")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE bpt_devs (id bigserial PRIMARY KEY, name text NOT NULL, \
         naive_at timestamp, tz_at timestamptz)",
    )
    .run()
    .on(&db)
    .await?;

    // save_infinity_and_beyond: both infinities round trip, on both column types.
    for (name, v) in [
        ("pos", Infinitable::Infinity),
        ("neg", Infinitable::NegInfinity),
    ] {
        let d = Dev::new()
            .set(Dev::name, name)
            .set(Dev::tz_at, v)
            .set(
                Dev::naive_at,
                match v {
                    Infinitable::Infinity => Infinitable::Infinity,
                    _ => Infinitable::NegInfinity,
                },
            )
            .create()
            .on(&db)
            .await?;
        let d = Dev::find(d.id).on(&db).await?;
        assert_eq!(d.tz_at, Some(v), "{name}");
        assert!(d.naive_at.unwrap().is_infinite(), "{name}");
    }

    // load_infinity_and_beyond: the server's own `'infinity'::timestamp` loads as infinite.
    raw::execute(
        "INSERT INTO bpt_devs (name, naive_at, tz_at) \
         VALUES ('lit', 'infinity'::timestamp, '-infinity'::timestamptz)",
    )
    .run()
    .on(&db)
    .await?;
    let lit = Dev::find_by(Dev::name.eq("lit")).on(&db).await?.unwrap();
    assert_eq!(lit.naive_at, Some(Infinitable::Infinity));
    assert_eq!(lit.tz_at, Some(Infinitable::NegInfinity));

    // bc_timestamp / leap year / year zero (Rails `Time.utc(0, 4, 7)` is PG year 0 = 1 BC).
    for (name, at) in [
        ("bc", utc(0, 1, 1) - chrono::Duration::weeks(1)),
        ("taihou", utc(-4, 2, 29)),
        ("yahagi", utc(0, 4, 7)),
    ] {
        let d = Dev::new()
            .set(Dev::name, name)
            .set(Dev::tz_at, Infinitable::Finite(at))
            .create()
            .on(&db)
            .await?;
        assert_eq!(
            Dev::find(d.id).on(&db).await?.tz_at,
            Some(Infinitable::Finite(at)),
            "{name}"
        );
    }
    Ok(())
}
