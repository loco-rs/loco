//! Infinity (D965): float infinities, `Infinitable` columns in `update_all` and `between`, and
//! dates before the common era.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::Infinitable;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d965_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
    pub f: Option<f64>,
    pub day: Option<Infinitable<Date>>,
}

const fn d(y: i32, m: u32, day: u32) -> Date {
    Date::from_ymd_opt(y, m, day).unwrap()
}

#[tokio::test]
async fn infinity_features() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d965_infinity: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d965_things")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d965_things (id bigserial PRIMARY KEY, name text NOT NULL, f float8, \
         day date)",
    )
    .run()
    .on(&db)
    .await?;

    // Float infinities and NaN survive a round trip.
    for (name, v) in [
        ("pos", f64::INFINITY),
        ("neg", f64::NEG_INFINITY),
        ("one", 1.5),
    ] {
        let t = Thing::new()
            .set(Thing::name, name)
            .set(Thing::f, v)
            .create()
            .on(&db)
            .await?;
        assert_eq!(Thing::find(t.id).on(&db).await?.f, Some(v), "{name}");
    }
    let nan = Thing::new()
        .set(Thing::name, "nan")
        .set(Thing::f, f64::NAN)
        .create()
        .on(&db)
        .await?;
    assert!(Thing::find(nan.id).on(&db).await?.f.unwrap().is_nan());

    // BC dates: chrono year 0 is 1 BC, -1 is 2 BC (PostgreSQL has no year zero).
    for (name, date) in [
        ("bc1", d(0, 1, 1)),
        ("bc2", d(-1, 12, 31)),
        ("leap", d(0, 2, 29)),
    ] {
        let t = Thing::new()
            .set(Thing::name, name)
            .set(Thing::day, Infinitable::Finite(date))
            .create()
            .on(&db)
            .await?;
        assert_eq!(
            Thing::find(t.id).on(&db).await?.day,
            Some(Infinitable::Finite(date)),
            "{name}"
        );
    }

    // `between` over infinite bounds takes every finite date and both infinities.
    Thing::new()
        .set(Thing::name, "pinf")
        .set(Thing::day, Infinitable::Infinity)
        .create()
        .on(&db)
        .await?;
    Thing::new()
        .set(Thing::name, "ninf")
        .set(Thing::day, Infinitable::NegInfinity)
        .create()
        .on(&db)
        .await?;
    let all = Thing::query()
        .filter(Thing::day.between(Infinitable::NegInfinity, Infinitable::Infinity))
        .count()
        .on(&db)
        .await?;
    assert_eq!(all, 5);
    let finite = Thing::query()
        .filter(Thing::day.between(
            Infinitable::Finite(d(-5, 1, 1)),
            Infinitable::Finite(d(5, 1, 1)),
        ))
        .count()
        .on(&db)
        .await?;
    assert_eq!(finite, 3);

    // `update_all` writes an infinity.
    let n = Thing::query()
        .filter(Thing::name.eq("bc1"))
        .change()
        .set(Thing::day, Infinitable::Infinity)
        .update_all()
        .on(&db)
        .await?;
    assert_eq!(n, 1);
    let inf = Thing::query()
        .filter(Thing::day.eq(Infinitable::Infinity))
        .count()
        .on(&db)
        .await?;
    assert_eq!(inf, 2);
    Ok(())
}
