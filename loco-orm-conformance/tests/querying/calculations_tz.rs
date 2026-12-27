//! `calculations_test.rb` `test_minimum_and_maximum_on_tz_aware_attributes` (queue 205, D2520, D4153). Under
//! `aware_attributes` with the zone "Pacific Time (US & Canada)" Rails returns `ActiveSupport::TimeWithZone` for
//! `minimum`/`maximum` of a datetime column. Here the columns are `Attr<ZonedAttr>`, read inside `with_zone`: the
//! aggregates are `TimeWithZone` values of that zone. The joined half (`Author.joins(:topics)`, run for
//! `"topics.written_on"` and `written_on`) uses `TzAuthor` / `TzTopic`, models of this file over `authors` and
//! `topics` (`has_many :topics, primary_key: "name", foreign_key: "author_name"`), so the shared models are left as
//! they are.
use chrono::{DateTime, Utc};
use loco_orm::sql::{max, min};
use loco_orm::types::Attr;
use loco_orm::zone::{with_zone, TimeWithZone, TimeZone, ZonedAttr};
use loco_orm_conformance::grouped;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics", "authors"];

type Written = Attr<ZonedAttr>;

#[model(table_name = "authors")]
#[has_many(topics: TzTopic, foreign_key = author_name, primary_key = name)]
pub struct TzAuthor {
    pub id: Id<TzAuthor>,
    pub name: String,
}

#[model(table_name = "topics")]
pub struct TzTopic {
    pub id: Id<TzTopic>,
    pub author_name: Option<String>,
    pub approved: bool,
    pub written_on: Option<Written>,
}

/// The class of a zoned time of the test's zone; a time of another zone is no answer.
fn zoned(t: &TimeWithZone) -> serde_json::Value {
    let class = if t.time_zone() == pacific() {
        "ActiveSupport::TimeWithZone"
    } else {
        "another zone"
    };
    serde_json::json!({ "__class": class })
}

fn pacific() -> TimeZone {
    TimeZone::named("Pacific Time (US & Canada)").unwrap()
}

/// The instant as Rails prints a `TimeWithZone` in a record: in UTC.
fn utc(t: &TimeWithZone) -> DateTime<Utc> {
    t.utc()
}

#[tokio::test]
async fn calculations__test_minimum_and_maximum_on_tz_aware_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let at = |t: Option<Written>| t.map(|w| w.0);
    with_zone(pacific(), async {
        let lo = at(TzTopic::query()
            .select(min(TzTopic::written_on))
            .one()
            .on(&tx)
            .await
            .unwrap())
        .unwrap();
        check("L1577", &utc(&lo));
        check("L1578", &zoned(&lo));
        let hi = at(TzTopic::query()
            .select(max(TzTopic::written_on))
            .one()
            .on(&tx)
            .await
            .unwrap())
        .unwrap();
        check("L1581", &utc(&hi));
        check("L1582", &zoned(&hi));

        let grouped_min: Vec<(bool, Option<Written>)> = TzTopic::query()
            .group(TzTopic::approved)
            .select((TzTopic::approved, min(TzTopic::written_on)))
            .all()
            .on(&tx)
            .await
            .unwrap();
        let zoned_min: Vec<_> = grouped_min
            .iter()
            .map(|(k, v)| (*k, at(v.clone()).unwrap()))
            .collect();
        check(
            "L1589",
            &grouped::map(zoned_min.iter().map(|(k, v)| (*k, utc(v)))),
        );
        check(
            "L1590",
            &zoned(&zoned_min.iter().find(|(k, _)| !*k).unwrap().1),
        );
        check(
            "L1591",
            &zoned(&zoned_min.iter().find(|(k, _)| *k).unwrap().1),
        );

        let grouped_max: Vec<(bool, Option<Written>)> = TzTopic::query()
            .group(TzTopic::approved)
            .select((TzTopic::approved, max(TzTopic::written_on)))
            .all()
            .on(&tx)
            .await
            .unwrap();
        let zoned_max: Vec<_> = grouped_max
            .iter()
            .map(|(k, v)| (*k, at(v.clone()).unwrap()))
            .collect();
        check(
            "L1598",
            &grouped::map(zoned_max.iter().map(|(k, v)| (*k, utc(v)))),
        );
        check(
            "L1599",
            &zoned(&zoned_max.iter().find(|(k, _)| !*k).unwrap().1),
        );
        check(
            "L1600",
            &zoned(&zoned_max.iter().find(|(k, _)| *k).unwrap().1),
        );

        // `assert_minimum_and_maximum_on_time_attributes_joins_with_column`, once for `:"topics.written_on"` and once
        // for `:written_on`: both name the joined table's column.
        for _ in 0..2 {
            let joined = || TzAuthor::query().joins(TzAuthor::topics);
            let hi = at(joined()
                .select(max(TzTopic::written_on))
                .one()
                .on(&tx)
                .await
                .unwrap())
            .unwrap();
            check("L1609", &utc(&hi));
            check("L1610", &zoned(&hi));
            let lo = at(joined()
                .select(min(TzTopic::written_on))
                .one()
                .on(&tx)
                .await
                .unwrap())
            .unwrap();
            check("L1613", &utc(&lo));
            check("L1614", &zoned(&lo));
            let by_max: Vec<(Id<TzAuthor>, Option<Written>)> = joined()
                .group(TzAuthor::id)
                .select((TzAuthor::id, max(TzTopic::written_on)))
                .order(TzAuthor::id)
                .all()
                .on(&tx)
                .await
                .unwrap();
            let by_max: Vec<_> = by_max
                .into_iter()
                .map(|(k, v)| (*k.get(), at(v).unwrap()))
                .collect();
            check(
                "L1622",
                &grouped::map(by_max.iter().map(|(k, v)| (*k, utc(v)))),
            );
            check("L1623", &zoned(&by_max[0].1));
            check("L1624", &zoned(&by_max[1].1));
            let by_min: Vec<(Id<TzAuthor>, Option<Written>)> = joined()
                .group(TzAuthor::id)
                .select((TzAuthor::id, min(TzTopic::written_on)))
                .order(TzAuthor::id)
                .all()
                .on(&tx)
                .await
                .unwrap();
            let by_min: Vec<_> = by_min
                .into_iter()
                .map(|(k, v)| (*k.get(), at(v).unwrap()))
                .collect();
            check(
                "L1627",
                &grouped::map(by_min.iter().map(|(k, v)| (*k, utc(v)))),
            );
            check("L1628", &zoned(&by_min[0].1));
            check("L1629", &zoned(&by_min[1].1));
        }
    })
    .await;
}
