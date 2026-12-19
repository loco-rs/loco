//! `infinity_test.rb` and the infinity rows of `date_test.rb` (D1956): infinite floats, dates
//! and timestamps (with and without a zone) through create/reload, `update_all` and an infinite
//! `between`. Rows that assign the *string* `"infinity"` or Ruby's `Float::INFINITY` to a
//! temporal attribute have one typed form here, `Infinitable::Infinity`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ea22_infinities")]
pub struct Inf {
    pub id: Id<Inf>,
    pub f: Option<f64>,
    pub at: Option<Infinitable<NaiveDateTime>>,
    pub tz: Option<Infinitable<Timestamp>>,
    pub day: Option<Infinitable<Date>>,
}

#[tokio::test]
async fn infinity_rows() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ea_pg_infinity_rows: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS ea22_infinities")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE ea22_infinities (id bigserial PRIMARY KEY, f float8, at timestamp, \
         tz timestamptz, day date)",
    )
    .run()
    .on(&db)
    .await?;

    // float: create/reload and update_all
    let r = Inf::new()
        .set(Inf::f, f64::INFINITY)
        .create()
        .on(&db)
        .await?;
    assert_eq!(Inf::find(r.id).on(&db).await?.f, Some(f64::INFINITY));
    let r = Inf::new().create().on(&db).await?;
    Inf::query()
        .filter(Inf::id.eq(r.id))
        .change()
        .set(Inf::f, f64::INFINITY)
        .update_all()
        .on(&db)
        .await?;
    assert_eq!(Inf::find(r.id).on(&db).await?.f, Some(f64::INFINITY));

    // datetime, timestamptz and date: create/reload of both infinities
    for pos in [true, false] {
        let (at, tz, day) = if pos {
            (
                Infinitable::Infinity,
                Infinitable::Infinity,
                Infinitable::Infinity,
            )
        } else {
            (
                Infinitable::NegInfinity,
                Infinitable::NegInfinity,
                Infinitable::NegInfinity,
            )
        };
        let r = Inf::new()
            .set(Inf::at, at)
            .set(Inf::tz, tz)
            .set(Inf::day, day)
            .create()
            .on(&db)
            .await?;
        let back = Inf::find(r.id).on(&db).await?;
        assert_eq!(back.at, Some(at));
        assert_eq!(back.tz, Some(tz));
        assert_eq!(back.day, Some(day));
    }

    // update_all with infinity on a datetime column
    let r = Inf::new().create().on(&db).await?;
    Inf::query()
        .filter(Inf::id.eq(r.id))
        .change()
        .set(Inf::at, Infinitable::Infinity)
        .set(Inf::tz, Infinitable::Infinity)
        .update_all()
        .on(&db)
        .await?;
    let back = Inf::find(r.id).on(&db).await?;
    assert_eq!(back.at, Some(Infinitable::Infinity));
    assert_eq!(back.tz, Some(Infinitable::Infinity));

    // where clause with an infinite range: a finite row is inside.
    raw::execute("DELETE FROM ea22_infinities")
        .run()
        .on(&db)
        .await?;
    let now = chrono::Utc::now();
    let rec = Inf::new()
        .set(Inf::at, Infinitable::Finite(now.naive_utc()))
        .set(Inf::tz, Infinitable::Finite(now))
        .set(Inf::day, Infinitable::Finite(now.date_naive()))
        .create()
        .on(&db)
        .await?;
    let at = Inf::query()
        .filter(Inf::at.between(Infinitable::NegInfinity, Infinitable::Infinity))
        .sole()
        .on(&db)
        .await?;
    assert_eq!(at.id, rec.id);
    let tz = Inf::query()
        .filter(Inf::tz.between(Infinitable::NegInfinity, Infinitable::Infinity))
        .sole()
        .on(&db)
        .await?;
    assert_eq!(tz.id, rec.id);
    let day = Inf::query()
        .filter(Inf::day.between(Infinitable::NegInfinity, Infinitable::Infinity))
        .sole()
        .on(&db)
        .await?;
    assert_eq!(day.id, rec.id);
    Ok(())
}
