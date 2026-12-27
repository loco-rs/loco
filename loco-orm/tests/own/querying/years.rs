//! Dates outside the years 0000 to 9999, which SQLite, keeping dates as text, cannot sort.
use loco_orm::prelude::*;
use loco_orm::{raw, Date, Error, Timestamp};

use super::common::dbs;
use super::run;

#[model(table_name = "far_days")]
pub struct FarDay {
    pub id: Id<Self>,
    pub day: Option<Date>,
    pub at: Option<Timestamp>,
}

fn day(year: i32) -> Date {
    Date::from_ymd_opt(year, 6, 1).unwrap()
}

fn at(year: i32) -> Timestamp {
    day(year).and_hms_opt(1, 2, 3).unwrap().and_utc()
}

#[tokio::test]
async fn a_far_date_compares_as_a_date_or_is_refused() {
    for db in dbs("qu_far_days").await {
        let db = &db;
        let sqlite = db.dialect() == loco_orm::Dialect::Sqlite;
        let kind = if sqlite { "timestamp" } else { "timestamptz" };
        run(
            db,
            &format!("CREATE TABLE far_days (id integer PRIMARY KEY, day date, at {kind})"),
        )
        .await;
        let years = [0, 1, 2024, 9999, 10_000, 100_000, -1];
        let mut kept = Vec::new();
        for (id, year) in (1_i64..).zip(years) {
            let new = || FarDay::new().set(FarDay::id, Id::<FarDay>::new(id));
            let days = new().set(FarDay::day, day(year)).set(FarDay::at, at(year));
            if sqlite && !(0..=9999).contains(&year) {
                let refused = [
                    (
                        "day",
                        new().set(FarDay::day, day(year)).create().on(db).await,
                    ),
                    ("at", new().set(FarDay::at, at(year)).create().on(db).await),
                ];
                for (name, result) in refused {
                    let Err(Error::UnstorableValue { column, .. }) = result else {
                        panic!("{year} {name}: {result:?}");
                    };
                    assert_eq!(column.as_deref(), Some(name));
                }
            } else {
                days.create().on(db).await.unwrap();
                kept.push(year);
            }
        }
        for year in years {
            let days = [
                FarDay::filter(FarDay::day.lt(day(year))),
                FarDay::filter(FarDay::at.lt(at(year))),
            ];
            let want = kept.iter().filter(|y| **y < year).count();
            for query in days {
                let found = query.count().on(db).await.unwrap();
                assert_eq!(usize::try_from(found).unwrap(), want, "before {year}");
            }
            let want = kept.iter().filter(|y| **y >= year).count();
            let found = FarDay::filter(FarDay::day.ge(day(year)));
            let found = found.count().on(db).await.unwrap();
            assert_eq!(usize::try_from(found).unwrap(), want, "from {year}");
        }
        // Through an expression no column is known: the value reads back all the same.
        let far = raw::query::<(Date,)>(if sqlite {
            "SELECT coalesce(?, day) FROM far_days LIMIT 1"
        } else {
            "SELECT coalesce($1::date, day) FROM far_days LIMIT 1"
        });
        let (far,) = far.bind(day(10_000)).one().on(db).await.unwrap();
        assert_eq!(far, day(10_000));
    }
}
