//! Ranges with an infinite end: Arel's `between` and `not_between` treat `Float::INFINITY` as no bound.
use loco_orm::pg::{Citext, Infinitable, PgNumeric};
use loco_orm::raw;

use super::*;

#[model(table_name = "readings")]
pub struct Reading {
    pub id: Id<Reading>,
    pub level: f64,
    pub small: f32,
}

#[model(table_name = "pg_readings")]
pub struct PgReading {
    pub id: Id<PgReading>,
    pub at: Infinitable<Timestamp>,
    pub size: PgNumeric,
    pub name: Citext,
}

const INF: f64 = f64::INFINITY;

fn condition<M: loco_orm::Model<QueryScope = M>>(db: &Db, cond: Cond<M>) -> String {
    let sql = M::filter(cond).to_sql(db.dialect()).unwrap();
    sql.split_once("WHERE ").unwrap().1.replace('"', "")
}

#[tokio::test]
async fn an_infinite_end_of_a_range_is_no_bound() {
    for options in targets("own_qb_ranges").await {
        let db = Db::connect_with(options).await.unwrap();
        let sql = |cond| condition::<Reading>(&db, cond);
        let level = Reading::level;
        // `between`: `a..Infinity` and `a...Infinity` are one condition in Rails too.
        let from = sql(level.ge(0.5));
        assert_eq!(sql(level.in_range(0.5..=INF)), from);
        assert_eq!(sql(level.in_range(0.5..INF)), from);
        assert_eq!(sql(level.in_range(-INF..=0.5)), sql(level.le(0.5)));
        assert_eq!(sql(level.in_range(-INF..0.5)), sql(level.lt(0.5)));
        for all in [
            sql(level.in_range(-INF..=INF)),
            sql(level.in_range(-INF..INF)),
            sql(level.in_range(-INF..)),
            sql(level.in_range(..INF)),
        ] {
            assert_eq!(all, "1=1");
        }
        // `not_between`.
        let below = sql(level.lt(0.5));
        assert_eq!(sql(level.not_in_range(0.5..=INF)), below);
        assert_eq!(sql(level.not_in_range(0.5..INF)), below);
        assert_eq!(sql(level.not_in_range(-INF..=0.5)), sql(level.gt(0.5)));
        assert_eq!(sql(level.not_in_range(-INF..0.5)), sql(level.ge(0.5)));
        assert_eq!(sql(level.not_in_range(-INF..INF)), "1=0");
        // No value lies in these.
        assert_eq!(sql(level.in_range(INF..)), "1=0");
        assert_eq!(sql(level.in_range(0.5..=-INF)), "1=0");
        assert_eq!(sql(level.not_in_range(INF..)), "1=1");
        // A `real` column.
        let small = Reading::small;
        assert_eq!(
            sql(small.in_range(0.5_f32..f32::INFINITY)),
            sql(small.ge(0.5_f32))
        );
        db.close().await;
    }
}

/// The rows are those of the condition: an infinite value is in `0.0..INFINITY`.
#[tokio::test]
async fn an_infinite_end_keeps_the_infinite_rows() {
    for options in targets("own_qb_range_rows").await {
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE readings (id bigint PRIMARY KEY, level double precision NOT NULL, small real NOT NULL)").await;
        for (id, level) in [(1_i64, -1.0), (2, 0.0), (3, INF), (4, -INF)] {
            raw::execute("INSERT INTO readings VALUES (?, ?, 0)")
                .portable()
                .bind(id)
                .bind(level)
                .run()
                .on(&db)
                .await
                .unwrap();
        }
        let ids = async |cond| {
            let q = Reading::filter(cond).order(Reading::id.asc());
            let found = q.all().on(&db).await.unwrap();
            found.iter().map(|r| *r.id.get()).collect::<Vec<_>>()
        };
        assert_eq!(ids(Reading::level.in_range(0.0..INF)).await, [2, 3]);
        assert_eq!(ids(Reading::level.not_in_range(0.0..INF)).await, [1, 4]);
        assert_eq!(ids(Reading::level.in_range(-INF..0.0)).await, [1, 4]);
        db.close().await;
    }
}

/// `infinity` of a PostgreSQL date, time or numeric is an infinite end; the word in a text column is a word.
#[tokio::test]
async fn an_infinite_time_or_numeric_is_no_bound() {
    for options in targets("own_qb_range_pg").await.into_iter().skip(1) {
        let db = Db::connect_with(options).await.unwrap();
        let sql = |cond| condition::<PgReading>(&db, cond);
        let (at, size, name) = (PgReading::at, PgReading::size, PgReading::name);
        let now = Infinitable::Finite(Timestamp::UNIX_EPOCH);
        assert_eq!(
            sql(at.in_range(now..Infinitable::Infinity)),
            sql(at.ge(now))
        );
        assert_eq!(
            sql(at.in_range(Infinitable::NegInfinity..=now)),
            sql(at.le(now))
        );
        assert_eq!(sql(at.in_range(Infinitable::Infinity..)), "1=0");
        let one = || PgNumeric::from(Decimal::ONE);
        assert_eq!(
            sql(size.in_range(one()..PgNumeric::Infinity)),
            sql(size.ge(one()))
        );
        assert_eq!(
            sql(size.not_in_range(one()..PgNumeric::Infinity)),
            sql(size.lt(one()))
        );
        let words = sql(name.in_range(Citext::from("a")..=Citext::from("infinity")));
        assert!(words.contains("BETWEEN"), "{words}");
        db.close().await;
    }
}
