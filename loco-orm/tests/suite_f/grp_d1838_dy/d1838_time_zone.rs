//! D1838 (over D1424): time-zone-aware attributes. `Zone` is Rails' `Time.zone` as a value:
//! `parse`/`at` read a wall-clock time in the zone (assignment), `local` shows a stored instant
//! in the zone (read). Mirrors `attributes_test#test_time_zone_aware_attribute` and
//! `array_test#test_datetime_with_timezone_awareness` (a `Time.zone.parse` string assigned, saved,
//! reloaded, equal and still in the zone). SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::rails_time::Zone;
use loco_orm::raw;

#[model(table_name = "d1838_zoned")]
pub struct Zoned {
    pub id: Id<Zoned>,
    pub at: Timestamp,
}

#[model(table_name = "d1838_zoned_arr")]
pub struct ZonedArr {
    pub id: Id<ZonedArr>,
    pub ats: Vec<Timestamp>,
}

#[test]
fn parse_reads_the_wall_clock_in_the_zone() {
    let pacific = Zone::named("America/Los_Angeles").unwrap();
    // winter: -08:00, summer: -07:00
    assert_eq!(
        pacific.parse("2016-01-01 10:00:00").unwrap().to_rfc3339(),
        "2016-01-01T18:00:00+00:00"
    );
    assert_eq!(
        pacific.parse("2016-07-01 10:00:00").unwrap().to_rfc3339(),
        "2016-07-01T17:00:00+00:00"
    );
    // a string with its own offset keeps it
    assert_eq!(
        pacific
            .parse("2016-01-01T10:00:00+05:00")
            .unwrap()
            .to_rfc3339(),
        "2016-01-01T05:00:00+00:00"
    );
    // clocks go back at 01:30 on 2016-11-06 (twice): the earlier; forward at 02:30 on 2016-03-13
    assert_eq!(
        pacific.parse("2016-11-06 01:30:00").unwrap().to_rfc3339(),
        "2016-11-06T08:30:00+00:00"
    );
    assert_eq!(
        pacific.parse("2016-03-13 02:30:00").unwrap().to_rfc3339(),
        "2016-03-13T10:30:00+00:00"
    );
    assert!(pacific.parse("not a time").is_err());
    assert!(Zone::named("Mars/Olympus").is_err());
    assert_eq!(
        Zone::utc().parse("2016-01-01 10:00").unwrap().to_rfc3339(),
        "2016-01-01T10:00:00+00:00"
    );
}

async fn scalar(db: &Db, ddl: &str) {
    raw::execute("DROP TABLE IF EXISTS d1838_zoned")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(ddl).run().on(db).await.unwrap();
    let pacific = Zone::named("America/Los_Angeles").unwrap();
    let wall = "2016-07-01 10:15:00";
    let row = Zoned::new()
        .set(Zoned::at, pacific.parse(wall).unwrap())
        .create()
        .on(db)
        .await
        .unwrap();
    let row = Zoned::find(row.id).on(db).await.unwrap();
    // same instant as `Time.zone.parse`, shown in the zone
    assert_eq!(row.at, pacific.parse(wall).unwrap());
    let shown = pacific.local(row.at);
    assert_eq!(shown.to_rfc3339(), "2016-07-01T10:15:00-07:00");
    assert_eq!(shown.timezone().name(), "America/Los_Angeles");
    assert!(!row.change().has_changes_to_save());
}

async fn array(db: &Db, ddl: &str) {
    raw::execute("DROP TABLE IF EXISTS d1838_zoned_arr")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(ddl).run().on(db).await.unwrap();
    let pacific = Zone::named("America/Los_Angeles").unwrap();
    let time = pacific.parse("2016-01-01 10:15:00").unwrap();
    let row = ZonedArr::new()
        .set(ZonedArr::ats, vec![time])
        .create()
        .on(db)
        .await
        .unwrap();
    let row = ZonedArr::find(row.id).on(db).await.unwrap();
    assert_eq!(row.ats, [time]);
    assert_eq!(
        pacific.local(row.ats[0]).to_rfc3339(),
        "2016-01-01T10:15:00-08:00"
    );
}

#[tokio::test]
async fn sqlite() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    scalar(
        &db,
        "CREATE TABLE d1838_zoned (id integer PRIMARY KEY AUTOINCREMENT, at datetime NOT NULL)",
    )
    .await;
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("skip: ORM_PG_URL not set");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    scalar(
        &db,
        "CREATE TABLE d1838_zoned (id bigserial PRIMARY KEY, at timestamptz NOT NULL)",
    )
    .await;
    array(
        &db,
        "CREATE TABLE d1838_zoned_arr (id bigserial PRIMARY KEY, ats timestamptz[] NOT NULL)",
    )
    .await;
    raw::execute("DROP TABLE d1838_zoned")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE d1838_zoned_arr")
        .run()
        .on(&db)
        .await
        .unwrap();
}
