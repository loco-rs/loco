//! A statement past the driver's bind limit has the values of its lists as literals: each must be the value a bind
//! would have been.
use chrono::{DateTime, NaiveDateTime, Utc};
use loco_orm::{raw, Cond, Decimal};

use super::*;

/// More than either driver binds.
const MANY: i32 = 66_000;

#[model(table_name = "literal_readings")]
pub struct Reading {
    pub id: Id<Reading>,
    pub float: Option<f64>,
    pub single: Option<f32>,
    pub exact: Option<Decimal>,
    pub local: Option<NaiveDateTime>,
    pub at: Option<DateTime<Utc>>,
}

/// The ids `cond` finds, with a statement that has its list as literals.
async fn found(db: &Db, cond: Cond<Reading>) -> Vec<i64> {
    let sent = support::statements(db);
    let rows = Reading::filter(cond).order(Reading::id).all().on(db).await;
    let sql = sent.all().pop().unwrap();
    assert!(!sql.contains("$1") && !sql.contains('?'), "a bind is left");
    rows.unwrap().into_iter().map(|r| *r.id.get()).collect()
}

#[tokio::test]
async fn a_literal_in_a_long_list_finds_what_the_bind_stored() {
    let floats = [
        0.0,
        -0.0,
        3.0,
        0.1 + 0.2,
        1e300,
        -1e300,
        f64::from_bits(1),
        -f64::from_bits(1),
        f64::MIN_POSITIVE,
        f64::MAX,
        f64::INFINITY,
        f64::NEG_INFINITY,
        9_007_199_254_740_992.0,
    ];
    let singles = [-0.0, 2.0, 0.1, f32::from_bits(1), f32::MAX, f32::INFINITY];
    let decimals = ["7", "0.1", "-123.45", "1234567890.12345"];
    let times = [
        "2024-03-05T06:07:08",
        "2024-03-05T06:07:08.000001",
        "2024-03-05T06:07:08.5",
        "9999-12-31T23:59:59.999999",
        "0001-01-01T00:00:00",
        "1969-12-31T23:59:59.999999",
    ];
    for options in targets("own_ql_readings").await {
        let db = Db::connect_with(options).await.unwrap();
        let (key, at) = if db.dialect() == Dialect::Postgres {
            ("bigserial PRIMARY KEY", "timestamptz")
        } else {
            ("INTEGER PRIMARY KEY", "timestamp")
        };
        run(
            &db,
            &format!(
                "CREATE TABLE literal_readings (id {key}, float double precision, single real, exact numeric, \
                 local timestamp, at {at})"
            ),
        )
        .await;

        // Each value, and next to it the nearest one, which must not be found.
        let mut ids = Vec::new();
        for v in floats {
            let row = Reading::new().set(Reading::float, v).create().on(&db).await;
            ids.push(*row.unwrap().id.get());
            if v.is_finite() && v != 0.0 && v.abs() > f64::MIN_POSITIVE && v.abs() < f64::MAX {
                let near = Reading::new().set(Reading::float, v.next_up());
                near.create().on(&db).await.unwrap();
            }
        }
        let filler = (0..MANY).map(|n| f64::from(n) + 0.75);
        let cond = Reading::float.in_list(filler.chain(floats));
        assert_eq!(found(&db, cond).await, ids, "{:?} float", db.dialect());

        ids.clear();
        for v in singles {
            let row = Reading::new().set(Reading::single, v).create();
            ids.push(*row.on(&db).await.unwrap().id.get());
        }
        let near = Reading::new().set(Reading::single, 0.1_f32.next_up());
        near.create().on(&db).await.unwrap();
        #[allow(clippy::cast_precision_loss, reason = "66 000 is exact")]
        let filler = (0..MANY).map(|n| n as f32 + 0.75);
        let cond = Reading::single.in_list(filler.chain(singles));
        assert_eq!(found(&db, cond).await, ids, "{:?} single", db.dialect());

        ids.clear();
        let decimals = decimals.map(|v| v.parse::<Decimal>().unwrap());
        for v in decimals {
            let row = Reading::new().set(Reading::exact, v).create();
            ids.push(*row.on(&db).await.unwrap().id.get());
        }
        let filler = (0..MANY).map(|n| Decimal::new(i64::from(n) * 100 + 77, 2));
        let cond = Reading::exact.in_list(filler.chain(decimals));
        assert_eq!(found(&db, cond).await, ids, "{:?} decimal", db.dialect());

        ids.clear();
        let times = times.map(|v| v.parse::<NaiveDateTime>().unwrap());
        for v in times {
            let row = Reading::new()
                .set(Reading::local, v)
                .set(Reading::at, v.and_utc());
            ids.push(*row.create().on(&db).await.unwrap().id.get());
            let near = v - chrono::TimeDelta::microseconds(2);
            if chrono::Datelike::year(&near) > 0 {
                let row = Reading::new()
                    .set(Reading::local, near)
                    .set(Reading::at, near.and_utc());
                row.create().on(&db).await.unwrap();
            }
        }
        let first = "2030-01-01T00:00:00".parse::<NaiveDateTime>().unwrap();
        let filler = || (0..MANY).map(move |n| first + chrono::TimeDelta::seconds(i64::from(n)));
        let cond = Reading::local.in_list(filler().chain(times));
        assert_eq!(found(&db, cond).await, ids, "{:?} local", db.dialect());
        // The literal names its zone: the session's does not change it.
        let cond = Reading::at.in_list(filler().chain(times).map(|v| v.and_utc()));
        let inside = db
            .transaction(async |tx| {
                if tx.dialect() == Dialect::Postgres {
                    raw::execute("SET LOCAL TIME ZONE 'Asia/Tokyo'")
                        .run()
                        .on(tx)
                        .await?;
                }
                Reading::filter(cond.clone())
                    .order(Reading::id)
                    .pluck(Reading::id)
                    .on(tx)
                    .await
            })
            .await
            .unwrap();
        let inside: Vec<i64> = inside.into_iter().map(|id| *id.get()).collect();
        assert_eq!(
            inside,
            ids,
            "{:?} at, in a session of another zone",
            db.dialect()
        );
        db.close().await;
    }
}
