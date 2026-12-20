//! Range value mechanics the Rails `range_test` rows exercise (D1613): every range type reads
//! back normalised, endless, beginless and empty ranges, microsecond and time zone fidelity,
//! range arrays, equality and `IN` over ranges, bulk update, and the migration DDL. PostgreSQL
//! only (SQLite reports `Unsupported`); the live run needs `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::ops::Bound;

use chrono::{FixedOffset, TimeZone};
use loco_orm::migrate::{Change, Direction, Migrations, Migrator, Schema};
use loco_orm::pg::{Infinitable, PgRange};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d1613_spans")]
pub struct Span {
    pub id: Id<Span>,
    pub name: String,
    pub r4: Option<PgRange<i32>>,
    pub r8: Option<PgRange<i64>>,
    pub num: Option<PgRange<Decimal>>,
    pub dr: Option<PgRange<Date>>,
    pub ts: Option<PgRange<NaiveDateTime>>,
    pub tz: Option<PgRange<Timestamp>>,
    pub tzs: Option<Vec<PgRange<Timestamp>>>,
    pub tss: Option<Vec<PgRange<NaiveDateTime>>>,
    pub inf: Option<PgRange<Infinitable<Timestamp>>>,
    pub infd: Option<PgRange<Infinitable<Date>>>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        s.create_table("d1613_spans", |t| {
            t.id();
            t.string("name");
            t.int4range("r4").null();
            t.int8range("r8").null();
            t.numrange("num").null();
            t.daterange("dr").null();
            t.tsrange("ts").null();
            t.tstzrange("tz").null();
        });
    }
}

const fn d(y: i32, m: u32, day: u32) -> Date {
    Date::from_ymd_opt(y, m, day).unwrap()
}
fn dec(s: &str) -> Decimal {
    s.parse().unwrap()
}
const fn ndt(h: u32, micro: u32) -> NaiveDateTime {
    d(2024, 3, 4).and_hms_micro_opt(h, 0, 0, micro).unwrap()
}
const fn at(h: u32, micro: u32) -> Timestamp {
    ndt(h, micro).and_utc()
}

#[test]
fn sql_snapshots() -> Result<()> {
    let q = Span::query().filter(Span::tz.eq(PgRange::from(at(1, 0)..at(2, 0))));
    let pg = q.clone().select(Span::id).to_sql(Dialect::Postgres)?;
    assert!(pg.contains("CAST($1 AS tstzrange)"), "{pg}");
    assert!(q.select(Span::id).to_sql(Dialect::Sqlite).is_err());
    let q = Span::query().filter(Span::tzs.eq(vec![PgRange::from(at(1, 0)..at(2, 0))]));
    let pg = q.clone().select(Span::id).to_sql(Dialect::Postgres)?;
    assert!(pg.contains("CAST($1 AS tstzrange[])"), "{pg}");
    assert!(q.select(Span::id).to_sql(Dialect::Sqlite).is_err());
    Ok(())
}

#[tokio::test]
async fn range_rows() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d1613_range_rows: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    raw::execute("DROP TABLE IF EXISTS d1613_spans")
        .run()
        .on(&db)
        .await?;
    let plan = Migrator::new(&db, Migrations::new().add(1, "d1613", Create))
        .plan(Direction::Up, Dialect::Postgres)?
        .join(";");
    for want in [
        r#""r4" int4range"#,
        r#""num" numrange"#,
        r#""ts" tsrange"#,
        r#""tz" tstzrange"#,
    ] {
        assert!(plan.contains(want), "{want}: {plan}");
    }
    raw::execute(
        "CREATE TABLE d1613_spans (id bigserial PRIMARY KEY, name text NOT NULL, r4 int4range, \
         r8 int8range, num numrange, dr daterange, ts tsrange, tz tstzrange, \
         tzs tstzrange[], tss tsrange[], inf tstzrange, infd daterange)",
    )
    .run()
    .on(&db)
    .await?;

    // Every range type round-trips; discrete ranges normalise to [lower, upper).
    let row = Span::new()
        .set(Span::name, "values")
        .set(
            Span::r4,
            PgRange::new(Bound::Excluded(1), Bound::Included(5)),
        )
        .set(Span::r8, PgRange::from(10..=20))
        .set(
            Span::num,
            PgRange::new(Bound::Included(dec("0.5")), Bound::Excluded(dec("9.25"))),
        )
        .set(Span::dr, PgRange::from(d(2024, 1, 1)..=d(2024, 1, 31)))
        .set(Span::ts, PgRange::from(ndt(1, 0)..ndt(2, 0)))
        .set(Span::tz, PgRange::from(at(1, 0)..at(2, 0)))
        .create()
        .on(&db)
        .await?;
    assert_eq!(row.r4, Some(PgRange::from(2..6)));
    assert_eq!(row.r8, Some(PgRange::from(10..21)));
    assert_eq!(
        row.num,
        Some(PgRange::new(
            Bound::Included(dec("0.5")),
            Bound::Excluded(dec("9.25"))
        ))
    );
    assert_eq!(row.dr, Some(PgRange::from(d(2024, 1, 1)..d(2024, 2, 1))));
    assert_eq!(row.ts, Some(PgRange::from(ndt(1, 0)..ndt(2, 0))));
    assert_eq!(row.tz, Some(PgRange::from(at(1, 0)..at(2, 0))));

    // Endless, beginless, unbounded and empty ranges.
    let row = Span::new()
        .set(Span::name, "open")
        .set(Span::r4, PgRange::from(5..))
        .set(Span::dr, PgRange::from(..d(2024, 1, 1)))
        .set(Span::ts, PgRange::from(..))
        .set(Span::tz, PgRange::empty())
        .create()
        .on(&db)
        .await?;
    let row = Span::find(row.id).on(&db).await?;
    assert_eq!(row.r4, Some(PgRange::from(5..)));
    assert_eq!(row.dr, Some(PgRange::from(..d(2024, 1, 1))));
    assert_eq!(row.ts, Some(PgRange::from(..)));
    assert!(row.tz.as_ref().unwrap().is_empty());
    assert!(row.r8.is_none());

    // Microseconds survive, and an instant given in another offset is the same instant.
    let plus9 = FixedOffset::east_opt(9 * 3600).unwrap();
    let local = plus9
        .with_ymd_and_hms(2024, 3, 4, 10, 0, 0)
        .unwrap()
        .with_timezone(&chrono::Utc);
    assert_eq!(local, at(1, 0));
    let row = Span::new()
        .set(Span::name, "usec")
        .set(Span::tz, PgRange::from(local..at(2, 123_456)))
        .set(Span::ts, PgRange::from(ndt(1, 987_654)..ndt(2, 1)))
        .create()
        .on(&db)
        .await?;
    let row = Span::find(row.id).on(&db).await?;
    assert_eq!(row.tz, Some(PgRange::from(at(1, 0)..at(2, 123_456))));
    assert_eq!(row.ts, Some(PgRange::from(ndt(1, 987_654)..ndt(2, 1))));

    // Range arrays.
    let tzs = vec![
        PgRange::from(at(1, 0)..at(2, 0)),
        PgRange::from(at(5, 7)..at(6, 0)),
    ];
    let tss = vec![PgRange::from(ndt(1, 0)..), PgRange::from(..ndt(0, 0))];
    let row = Span::new()
        .set(Span::name, "arrays")
        .set(Span::tzs, tzs.clone())
        .set(Span::tss, tss.clone())
        .create()
        .on(&db)
        .await?;
    let row = Span::find(row.id).on(&db).await?;
    assert_eq!(row.tzs, Some(tzs.clone()));
    assert_eq!(row.tss, Some(tss));

    // Equality and IN over ranges (Rails where(range: r) and where(range: [r1, r2])).
    let hit = Span::query()
        .filter(Span::tz.eq(PgRange::from(at(1, 0)..at(2, 0))))
        .all()
        .on(&db)
        .await?;
    assert_eq!(hit.len(), 1);
    assert_eq!(hit[0].name, "values");
    let hit = Span::query()
        .filter(Span::r4.in_list([PgRange::from(2..6), PgRange::from(5..)]))
        .order(Span::id.asc())
        .all()
        .on(&db)
        .await?;
    assert_eq!(
        hit.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["values", "open"]
    );
    let hit = Span::query()
        .filter(Span::tzs.eq(tzs))
        .all()
        .on(&db)
        .await?;
    assert_eq!(hit.len(), 1);

    // update_all with a range value.
    Span::query()
        .filter(Span::name.eq("values"))
        .change()
        .set(Span::r4, PgRange::from(100..200))
        .update_all()
        .on(&db)
        .await?;
    let row = Span::query()
        .filter(Span::name.eq("values"))
        .first()
        .on(&db)
        .await?
        .unwrap();
    assert_eq!(row.r4, Some(PgRange::from(100..200)));

    // Infinite bounds: a finite-bounded range type refuses them (typed decode error), and an
    // `Infinitable` range holds them and round-trips (D1614).
    raw::execute(
        "INSERT INTO d1613_spans (name, ts) VALUES ('inf', '[-infinity,infinity]'::tsrange)",
    )
    .run()
    .on(&db)
    .await?;
    let read = Span::query()
        .filter(Span::name.eq("inf"))
        .first()
        .on(&db)
        .await;
    assert!(read.is_err(), "{read:?}");
    let all = PgRange::new(
        Bound::Included(Infinitable::NegInfinity),
        Bound::Excluded(Infinitable::Infinity),
    );
    let half = PgRange::new(
        Bound::Included(Infinitable::Finite(at(1, 5))),
        Bound::Excluded(Infinitable::Infinity),
    );
    let row = Span::new()
        .set(Span::name, "infinite")
        .set(Span::inf, half.clone())
        .set(
            Span::infd,
            PgRange::new(
                Bound::Included(Infinitable::Finite(d(2024, 1, 1))),
                Bound::Excluded(Infinitable::Infinity),
            ),
        )
        .create()
        .on(&db)
        .await?;
    let row = Span::find(row.id).on(&db).await?;
    assert_eq!(row.inf, Some(half.clone()));
    assert_eq!(
        row.infd.as_ref().and_then(|r| r.upper()),
        Some(&Bound::Excluded(Infinitable::Infinity))
    );
    let row = Span::new()
        .set(Span::name, "neg")
        .set(Span::inf, all.clone())
        .create()
        .on(&db)
        .await?;
    assert_eq!(Span::find(row.id).on(&db).await?.inf, Some(all));
    let hit = Span::query()
        .filter(Span::inf.eq(half))
        .all()
        .on(&db)
        .await?;
    assert_eq!(hit.len(), 1);
    Ok(())
}
