//! `date_time_precision_test.rb`.
use crate::common::{column, dump_foos};
use chrono::{NaiveDate, NaiveDateTime, Timelike};
use loco_orm::migrate::{set_datetime_type, DatetimeType};
use loco_orm_conformance::ar::vi::{ViFooNoPrecision, ViFooP0P4, ViFooP0P6, ViFooTz};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::oracle::check_passes;
use loco_orm_conformance::prelude::*;

/// `Time.now.change(nsec: 123456789)`.
fn with_nanos(nanos: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2024, 3, 5)
        .and_then(|d| d.and_hms_nano_opt(10, 20, 30, nanos))
        .expect("a valid time")
}

/// `create_table(:foos, force: true)`, then the two `add_column` calls.
async fn foos(first: Option<u32>, second: Option<u32>) -> Mig {
    let mut m = Mig::new().await;
    m.apply(move |s| {
        s.create_table("foos", |t| {
            t.id();
        });
        s.add_column("foos", "created_at", |c| {
            c.datetime().null().precision(first);
        });
        s.add_column("foos", "updated_at", |c| {
            c.datetime().null().precision(second);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create foos: {e}"));
    m
}

#[tokio::test]
async fn date_time_precision__test_datetime_precision_is_truncated_on_assignment() {
    let m = foos(Some(0), Some(6)).await;
    let time = with_nanos(123_456_789);
    let foo = ViFooP0P6::new()
        .set(ViFooP0P6::created_at, time)
        .set(ViFooP0P6::updated_at, time);
    check(
        "L39",
        &foo.attribute(ViFooP0P6::created_at).map(|t| t.nanosecond()),
    );
    check(
        "L40",
        &foo.attribute(ViFooP0P6::updated_at).map(|t| t.nanosecond()),
    );
    let saved = foo.create().on(m.db()).await.expect("ok");
    let foo = ViFooP0P6::find(saved.id).on(m.db()).await.expect("ok");
    check("L45", &foo.created_at.map(|t| t.nanosecond()));
    check("L46", &foo.updated_at.map(|t| t.nanosecond()));
}

#[tokio::test]
async fn date_time_precision__test_no_datetime_precision_isnt_truncated_on_assignment() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
        });
        s.add_column("foos", "created_at", |c| {
            c.datetime().null().precision(None);
        });
        s.add_column("foos", "updated_at", |c| {
            c.datetime().null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create foos: {e}"));
    let time = with_nanos(123);
    let foo = ViFooNoPrecision::new()
        .set(ViFooNoPrecision::created_at, time)
        .set(ViFooNoPrecision::updated_at, time);
    check(
        "L58",
        &foo.attribute(ViFooNoPrecision::created_at)
            .map(|t| t.nanosecond()),
    );
    check(
        "L59",
        &foo.attribute(ViFooNoPrecision::updated_at)
            .map(|t| t.nanosecond()),
    );
    let saved = foo.create().on(m.db()).await.expect("ok");
    let foo = ViFooNoPrecision::find(saved.id)
        .on(m.db())
        .await
        .expect("ok");
    check("L64", &foo.created_at.map(|t| t.nanosecond()));
    check("L65", &foo.updated_at.map(|t| t.nanosecond()));
}

/// `Time#to_s` of a UTC time.
fn ruby_to_s(t: NaiveDateTime) -> String {
    t.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

#[tokio::test]
async fn date_time_precision__test_formatting_datetime_according_to_precision() {
    let m = foos(Some(0), Some(4)).await;
    let date = NaiveDate::from_ymd_opt(2014, 8, 17)
        .and_then(|d| d.and_hms_micro_opt(12, 30, 0, 999_999))
        .expect("a valid time");
    ViFooP0P4::new()
        .set(ViFooP0P4::created_at, date)
        .set(ViFooP0P4::updated_at, date)
        .create()
        .on(m.db())
        .await
        .expect("ok");
    let found = ViFooP0P4::find_by(ViFooP0P4::created_at.eq(date))
        .on(m.db())
        .await
        .expect("ok");
    let record = |foo: &ViFooP0P4| {
        let stamp =
            |t: Option<NaiveDateTime>| t.map(|t| t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string());
        serde_json::json!({
            "__record": "DateTimePrecisionTest::Foo",
            "attributes": { "id": foo.id.get(), "created_at": stamp(foo.created_at), "updated_at": stamp(foo.updated_at) },
        })
    };
    check("L102", &record(found.as_ref().unwrap()));
    check(
        "L103",
        &ViFooP0P4::filter(ViFooP0P4::updated_at.eq(date))
            .count()
            .on(m.db())
            .await
            .unwrap(),
    );
    let foo = found.expect("ok");
    let (created, updated) = (foo.created_at.unwrap(), foo.updated_at.unwrap());
    check("L104", &created.and_utc().timestamp());
    check("L105", &ruby_to_s(created));
    check("L106", &ruby_to_s(updated));
    check("L107", &(created.nanosecond() / 1000));
    check("L108", &(updated.nanosecond() / 1000));
}

#[tokio::test]
async fn date_time_precision__test_invalid_datetime_precision_raises_error() {
    let mut m = Mig::new().await;
    let created = m
        .apply(|s| {
            s.create_table("foos", |t| {
                t.id();
                t.timestamps().precision(7);
            });
        })
        .await;
    check_err("L86", &created);
}

/// `with_postgresql_datetime_type(:timestamptz) { .. }`: put back when dropped.
struct DatetimeAs;

impl DatetimeAs {
    fn timestamptz() -> Self {
        set_datetime_type(DatetimeType::Timestamptz);
        Self
    }
}

impl Drop for DatetimeAs {
    fn drop(&mut self) {
        set_datetime_type(DatetimeType::Timestamp);
    }
}

#[tokio::test]
async fn date_time_precision__test_formatting_datetime_according_to_precision_using_timestamptz() {
    // `if current_adapter?(:PostgreSQLAdapter)`: no other dialect has a `timestamptz`
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let mut m = Mig::new().await;
    let _type = DatetimeAs::timestamptz();
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.datetime("created_at").null().precision(0);
            t.datetime("updated_at").null().precision(4);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create foos: {e}"));
    let date = NaiveDate::from_ymd_opt(2014, 8, 17)
        .and_then(|d| d.and_hms_micro_opt(12, 30, 0, 999_999))
        .expect("a valid time")
        .and_utc();
    ViFooTz::new()
        .set(ViFooTz::created_at, date)
        .set(ViFooTz::updated_at, date)
        .create()
        .on(m.db())
        .await
        .expect("ok");
    let found = ViFooTz::find_by(ViFooTz::created_at.eq(date))
        .on(m.db())
        .await
        .expect("ok");
    let stamp = |t: Option<chrono::DateTime<chrono::Utc>>| {
        t.map(|t| t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
    };
    let foo = found.expect("ok");
    check(
        "L142",
        &serde_json::json!({
            "__record": "DateTimePrecisionTest::Foo",
            "attributes": { "id": foo.id.get(), "created_at": stamp(foo.created_at), "updated_at": stamp(foo.updated_at) },
        }),
    );
    check(
        "L143",
        &ViFooTz::filter(ViFooTz::updated_at.eq(date))
            .count()
            .on(m.db())
            .await
            .unwrap(),
    );
    let (created, updated) = (foo.created_at.unwrap(), foo.updated_at.unwrap());
    check("L144", &created.timestamp());
    let to_s = |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%d %H:%M:%S UTC").to_string();
    check("L145", &to_s(created));
    check("L146", &to_s(updated));
    check("L147", &(created.nanosecond() / 1000));
    check("L148", &(updated.nanosecond() / 1000));
}

/// `create_table(:foos, force: true) { |t| t.timestamps precision: p }` (`None` is `precision: nil`).
async fn timestamps(precision: Option<u32>) -> Mig {
    let mut m = Mig::new().await;
    m.apply(move |s| {
        s.create_table("foos", |t| {
            t.id();
            t.timestamps().precision(precision);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create foos: {e}"));
    m
}

#[tokio::test]
async fn date_time_precision__test_datetime_data_type_with_precision() {
    let m = foos(Some(0), Some(5)).await;
    check("L27", &column(&m, "created_at").await.precision);
    check("L28", &column(&m, "updated_at").await.precision);
}

#[tokio::test]
async fn date_time_precision__test_timestamps_helper_with_custom_precision() {
    let m = timestamps(Some(4)).await;
    check("L73", &column(&m, "created_at").await.precision);
    check("L74", &column(&m, "updated_at").await.precision);
}

#[tokio::test]
async fn date_time_precision__test_passing_precision_to_datetime_does_not_set_limit() {
    let m = timestamps(Some(4)).await;
    check("L81", &column(&m, "created_at").await.limit);
    check("L82", &column(&m, "updated_at").await.limit);
}

#[tokio::test]
async fn date_time_precision__test_schema_dump_with_default_precision_is_not_dumped() {
    let m = timestamps(Some(6)).await;
    let out = dump_foos(&m).await;
    // `null: false` and no `precision:`: NOT NULL is the builder's default and `.null()` is what
    // makes a column nullable, so the line must end right after the name (neither `.null()` nor
    // `.precision(..)`); the `;` anchor rejects either suffix.
    // Rails' `datetime` is `timestamp` in PostgreSQL's own spelling (D129: systematic).
    check_match(
        "L235",
        &out,
        r#"t\.(?:datetime|timestamp)\("created_at"\);"#,
    );
    check_match(
        "L236",
        &out,
        r#"t\.(?:datetime|timestamp)\("updated_at"\);"#,
    );
}

#[tokio::test]
async fn date_time_precision__test_schema_dump_with_without_precision_has_precision_as_nil() {
    let m = timestamps(None).await;
    let out = dump_foos(&m).await;
    // `precision: nil, null: false`: NOT NULL is the builder default (no `.null()`), and a column
    // with no fractional digits is the one a dump must mark, so `.precision(None)` is the whole
    // suffix. D129: Rails' `datetime` is `timestamp` in PostgreSQL's own spelling.
    check_match(
        "L244",
        &out,
        r#"t\.(?:datetime|timestamp)\("created_at"\)\.precision\(None\);"#,
    );
    check_match(
        "L245",
        &out,
        r#"t\.(?:datetime|timestamp)\("updated_at"\)\.precision\(None\);"#,
    );
}

#[tokio::test]
async fn date_time_precision__test_datetime_precision_with_zero_should_be_dumped() {
    // `if current_adapter?(:PostgreSQLAdapter)`: SQLite keeps no precision of its own
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let m = timestamps(Some(0)).await;
    let out = dump_foos(&m).await;
    check_match(
        "L254",
        &out,
        r#"t\.(?:datetime|timestamp)\("created_at"\)\.precision\(0\);"#,
    );
    check_match(
        "L255",
        &out,
        r#"t\.(?:datetime|timestamp)\("updated_at"\)\.precision\(0\);"#,
    );
}

/// `create_table(:foos, force: true) { |t| t.datetime :happened_at }`.
async fn foos_happened_at() -> Mig {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.datetime("happened_at").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create foos: {e}"));
    m
}

#[tokio::test]
async fn date_time_precision__test_writing_a_blank_attribute() {
    use loco_orm::types::cast;
    use loco_orm_conformance::ar::assoc::xn::XnFoo;
    let m = foos_happened_at().await;
    // `Foo.create!(happened_at: nil)` and `happened_at: ""`: a blank string casts to nil.
    let nil = XnFoo::new()
        .set(XnFoo::happened_at, None)
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L180", &nil.happened_at);
    let blank = XnFoo::new()
        .set(
            XnFoo::happened_at,
            cast::datetime("").map(|t| t.naive_utc()),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L181", &blank.happened_at);
}

#[tokio::test]
async fn date_time_precision__test_writing_a_date_attribute() {
    use loco_orm_conformance::ar::assoc::xn::XnFoo;
    let m = foos_happened_at().await;
    // `happened_at: Date.new(2001, 2, 3)`: a date written to a datetime column is midnight of it.
    let date = NaiveDate::from_ymd_opt(2001, 2, 3).unwrap();
    let made = XnFoo::new()
        .set(XnFoo::happened_at, date.and_hms_opt(0, 0, 0).unwrap())
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L190", &made.happened_at.map(|t| t.date().to_string()));
    loco_orm_conformance::oracle::check_passes(
        "L190#0",
        made.happened_at == date.and_hms_opt(0, 0, 0),
    );
}

async fn foos_happened_at_tz() -> Option<Mig> {
    // `if current_adapter?(:PostgreSQLAdapter)`: no other dialect has a `timestamptz`.
    if loco_orm_conformance::oracle::rails_skipped() {
        return None;
    }
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.id();
            t.timestamp("happened_at").null();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create foos: {e}"));
    Some(m)
}

#[tokio::test]
async fn date_time_precision__test_writing_a_blank_attribute_timestamptz() {
    use loco_orm::types::cast;
    use loco_orm_conformance::ar::assoc::xn::XnFooTz;
    let Some(m) = foos_happened_at_tz().await else {
        return;
    };
    let nil = XnFooTz::new()
        .set(XnFooTz::happened_at, None)
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L200", &nil.happened_at);
    let blank = XnFooTz::new()
        .set(XnFooTz::happened_at, cast::datetime(""))
        .create()
        .on(m.db())
        .await
        .unwrap();
    check("L201", &blank.happened_at);
}

#[tokio::test]
async fn date_time_precision__test_writing_a_date_attribute_timestamptz() {
    use loco_orm_conformance::ar::assoc::xn::XnFooTz;
    let Some(m) = foos_happened_at_tz().await else {
        return;
    };
    let date = NaiveDate::from_ymd_opt(2001, 2, 3).unwrap();
    let made = XnFooTz::new()
        .set(
            XnFooTz::happened_at,
            date.and_hms_opt(0, 0, 0).unwrap().and_utc(),
        )
        .create()
        .on(m.db())
        .await
        .unwrap();
    check(
        "L212",
        &made.happened_at.map(|t| t.date_naive().to_string()),
    );
    loco_orm_conformance::oracle::check_passes(
        "L212#0",
        made.happened_at.map(|t| t.naive_utc()) == date.and_hms_opt(0, 0, 0),
    );
}

// ---- time-zone aware (D3027): `with_timezone_config aware_attributes: true, zone: "Pacific Time (US & Canada)"` ----

use loco_orm::types::Attr;
use loco_orm::zone::{with_zone, TimeWithZone, TimeZone, ZonedAttr};

/// `foos` with zone-aware `created_at` (precision 0) and `updated_at` (precision 4).
#[model(table_name = "foos")]
pub struct ZoneFoo {
    pub id: Id<ZoneFoo>,
    #[timestamp(none)]
    #[column(precision = 0)]
    pub created_at: Option<Attr<ZonedAttr>>,
    #[timestamp(none)]
    #[column(precision = 4)]
    pub updated_at: Option<Attr<ZonedAttr>>,
}

async fn zone_aware_precision(keys: [&str; 7], timestamptz: bool) {
    let m = if timestamptz {
        let mut m = Mig::new().await;
        m.apply(|s| {
            s.create_table("foos", |t| {
                t.id();
                t.timestamp("created_at").precision(0);
                t.timestamp("updated_at").precision(4);
            });
        })
        .await
        .unwrap_or_else(|e| panic!("create foos: {e}"));
        m
    } else {
        foos(Some(0), Some(4)).await
    };
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    Box::pin(with_zone(pacific, async {
        let date = pacific.show(
            NaiveDate::from_ymd_opt(2014, 8, 17)
                .and_then(|d| d.and_hms_micro_opt(12, 30, 0, 999_999))
                .expect("a valid time")
                .and_utc(),
        );
        let given = |t: TimeWithZone| Attr::<ZonedAttr>::cast(t).unwrap().unwrap();
        ZoneFoo::new()
            .set(ZoneFoo::created_at, given(date))
            .set(ZoneFoo::updated_at, given(date))
            .create()
            .on(m.db())
            .await
            .expect("ok");
        let found = ZoneFoo::filter(ZoneFoo::created_at.eq(given(date)))
            .first()
            .on(m.db())
            .await
            .expect("ok");
        check_passes(keys[0], found.is_some());
        check(
            keys[1],
            &ZoneFoo::filter(ZoneFoo::updated_at.eq(given(date)))
                .count()
                .on(m.db())
                .await
                .unwrap(),
        );
        let row = found.expect("ok");
        let (created, updated) = (row.created_at.unwrap().0, row.updated_at.unwrap().0);
        check(keys[2], &created.utc().timestamp());
        check(keys[3], &created.to_rails_string());
        check(keys[4], &updated.to_rails_string());
        check(keys[5], &(created.utc().timestamp_subsec_micros()));
        check(keys[6], &(updated.utc().timestamp_subsec_micros()));
    }))
    .await;
}

#[tokio::test]
async fn date_time_precision__test_formatting_datetime_according_to_precision_when_time_zone_aware()
{
    Box::pin(zone_aware_precision(
        ["L121", "L122", "L123", "L124", "L125", "L126", "L127"],
        false,
    ))
    .await;
}

#[tokio::test]
async fn date_time_precision__test_formatting_datetime_according_to_precision_when_time_zone_aware_using_timestamptz(
) {
    // `if current_adapter?(:PostgreSQLAdapter)`: no other dialect has a `timestamptz`.
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    Box::pin(zone_aware_precision(
        ["L163", "L164", "L165", "L166", "L167", "L168", "L169"],
        true,
    ))
    .await;
}

#[model(table_name = "foos")]
pub struct ZoneHappened {
    pub id: Id<ZoneHappened>,
    pub happened_at: Option<Attr<ZonedAttr>>,
}

#[tokio::test]
async fn date_time_precision__test_writing_a_time_with_zone_attribute_timestamptz() {
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        // `Time.zone.now`, written to an aware attribute and read back from the draft.
        let now = pacific.show(chrono::Utc::now());
        let zone = now.zone();
        let foo = ZoneHappened::query().build(ZoneHappened::new().set(
            ZoneHappened::happened_at,
            Attr::<ZonedAttr>::cast(now).unwrap().unwrap(),
        ));
        let happened_at = foo.read(ZoneHappened::happened_at).unwrap();
        // The zone is that of the day (PST or PDT), so Rails recorded it as volatile.
        loco_orm_conformance::oracle::check_held(
            "L224",
            &["assert_equal"],
            happened_at.0.zone() == zone && ["PST", "PDT"].contains(&zone.as_str()),
        );
    })
    .await;
}
