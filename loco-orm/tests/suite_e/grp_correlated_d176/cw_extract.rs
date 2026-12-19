//! `loco_orm::sql::extract` (unit CW, D561): `EXTRACT(part FROM col)` on PostgreSQL, `strftime`
//! on SQLite. SQLite always; Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §166
//! is `guide_extract`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{cast, extract, DatePart};

#[model(table_name = "cwx_events")]
pub struct Event {
    pub id: Id<Event>,
    pub at: Option<NaiveDateTime>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE cwx_events (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS cwx_events",
    "CREATE TABLE cwx_events (id bigserial PRIMARY KEY, at timestamp)",
];

/// `Event.pick(Arel.sql("EXTRACT(YEAR FROM at)"))`, typed.
async fn guide_extract(db: &Db) -> Result<()> {
    let year: Option<i64> = Event::query()
        .select(cast::<i64, _>(extract(DatePart::Year, Event::at)))
        .filter(Event::at.is_not_null())
        .first()
        .on(db)
        .await?
        .flatten();
    assert_eq!(year, Some(2024));
    Ok(())
}

async fn every_check_postgres(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    raw::execute("INSERT INTO cwx_events (at) VALUES ('2024-03-05 14:30:15')")
        .run()
        .on(db)
        .await?;
    raw::execute("INSERT INTO cwx_events (at) VALUES (NULL)")
        .run()
        .on(db)
        .await?;
    guide_extract(db).await?;
    for (part, expected) in [
        (DatePart::Month, 3),
        (DatePart::Day, 5),
        (DatePart::Hour, 14),
        (DatePart::Minute, 30),
        (DatePart::Second, 15),
        (DatePart::DayOfWeek, 2),
        (DatePart::DayOfYear, 65),
    ] {
        let got: Option<i64> = Event::query()
            .filter(Event::at.is_not_null())
            .select(cast::<i64, _>(extract(part, Event::at)))
            .first()
            .on(db)
            .await?
            .flatten();
        assert_eq!(got, Some(expected), "{part:?}");
    }
    // A NULL timestamp extracts to NULL.
    let nulls: Option<i64> = Event::query()
        .filter(Event::at.is_null())
        .select(cast::<i64, _>(extract(DatePart::Year, Event::at)))
        .first()
        .on(db)
        .await?
        .flatten();
    assert_eq!(nulls, None);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    // SQLite has no EXTRACT: it reads each field with strftime (D956), same values as PostgreSQL.
    raw::execute("INSERT INTO cwx_events (at) VALUES ('2024-03-05 14:30:15.000000')")
        .run()
        .on(&db)
        .await?;
    raw::execute("INSERT INTO cwx_events (at) VALUES (NULL)")
        .run()
        .on(&db)
        .await?;
    guide_extract(&db).await?;
    for (part, expected) in [
        (DatePart::Month, 3),
        (DatePart::Day, 5),
        (DatePart::Hour, 14),
        (DatePart::Minute, 30),
        (DatePart::Second, 15),
        (DatePart::DayOfWeek, 2),
        (DatePart::DayOfYear, 65),
    ] {
        let got: Option<i64> = Event::query()
            .filter(Event::at.is_not_null())
            .select(extract(part, Event::at))
            .first()
            .on(&db)
            .await?
            .flatten();
        assert_eq!(got, Some(expected), "{part:?}");
    }
    let nulls: Option<i64> = Event::query()
        .filter(Event::at.is_null())
        .select(extract(DatePart::Year, Event::at))
        .first()
        .on(&db)
        .await?
        .flatten();
    assert_eq!(nulls, None);
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cw_extract: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check_postgres(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE cwx_events").run().on(&db).await?;
    Ok(())
}
