//! `time_precision_test.rb`.
use chrono::{NaiveDate, NaiveTime, Timelike};
use loco_orm_conformance::ar::vi::{ViTimeNoPrecision, ViTimeP0P4, ViTimeP0P6};
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::prelude::*;

async fn foos(first: Option<u32>, second: Option<u32>) -> Mig {
    let mut m = Mig::new().await;
    m.apply(move |s| {
        s.create_table("foos", |t| {
            t.id();
        });
        s.add_column("foos", "start", |c| {
            c.time().null().precision(first);
        });
        s.add_column("foos", "finish", |c| {
            c.time().null().precision(second);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create foos: {e}"));
    m
}

fn at(nanos: u32) -> NaiveTime {
    NaiveTime::from_hms_nano_opt(10, 20, 30, nanos).expect("a valid time")
}

#[tokio::test]
async fn time_precision__test_time_precision_is_truncated_on_assignment() {
    let m = foos(Some(0), Some(6)).await;
    let time = at(123_456_789);
    let foo = ViTimeP0P6::new().start(time).finish(time);
    check(
        "L38",
        &foo.attribute(ViTimeP0P6::start).map(|t| t.nanosecond()),
    );
    check(
        "L39",
        &foo.attribute(ViTimeP0P6::finish).map(|t| t.nanosecond()),
    );
    let saved = foo.create(m.db()).await.expect("ok");
    let foo = ViTimeP0P6::find(saved.id, m.db()).await.expect("ok");
    check("L44", &foo.start.map(|t| t.nanosecond()));
    check("L45", &foo.finish.map(|t| t.nanosecond()));
}

#[tokio::test]
async fn time_precision__test_no_time_precision_isnt_truncated_on_assignment() {
    let m = foos(None, Some(6)).await;
    let time = at(123);
    let foo = ViTimeNoPrecision::new().start(time).finish(time);
    check(
        "L57",
        &foo.attribute(ViTimeNoPrecision::start)
            .map(|t| t.nanosecond()),
    );
    check(
        "L58",
        &foo.attribute(ViTimeNoPrecision::finish)
            .map(|t| t.nanosecond()),
    );
    let saved = foo.create(m.db()).await.expect("ok");
    let foo = ViTimeNoPrecision::find(saved.id, m.db()).await.expect("ok");
    check("L63", &foo.start.map(|t| t.nanosecond()));
    check("L64", &foo.finish.map(|t| t.nanosecond()));
}

#[tokio::test]
async fn time_precision__test_invalid_time_precision_raises_error() {
    let mut m = Mig::new().await;
    let created = m
        .apply(|s| {
            s.create_table("foos", |t| {
                t.id();
                t.time("start").precision(7);
                t.time("finish").precision(7);
            });
        })
        .await;
    check_err("L78", &created);
}

#[tokio::test]
async fn time_precision__test_formatting_time_according_to_precision() {
    let m = foos(Some(0), Some(4)).await;
    let time = NaiveTime::from_hms_micro_opt(12, 30, 0, 999_999).expect("a valid time");
    ViTimeP0P4::new()
        .start(time)
        .finish(time)
        .create(m.db())
        .await
        .expect("ok");
    let found = ViTimeP0P4::filter(ViTimeP0P4::start.eq(time))
        .first(m.db())
        .await
        .expect("ok");
    let record = |foo: &ViTimeP0P4| {
        let day = NaiveDate::from_ymd_opt(2000, 1, 1).expect("a date");
        let stamp = |t: Option<NaiveTime>| {
            t.map(|t| day.and_time(t).format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
        };
        serde_json::json!({
            "__record": "TimePrecisionTest::Foo",
            "attributes": { "id": foo.id.get(), "start": stamp(foo.start), "finish": stamp(foo.finish) },
        })
    };
    check("L95", &record(found.as_ref().unwrap()));
    check(
        "L96",
        &ViTimeP0P4::filter(ViTimeP0P4::finish.eq(time))
            .count(m.db())
            .await
            .unwrap(),
    );
    let foo = found.expect("ok");
    let day = NaiveDate::from_ymd_opt(2000, 1, 1).expect("a date");
    let show = |t: NaiveTime| day.and_time(t).format("%Y-%m-%d %H:%M:%S UTC").to_string();
    check("L97", &show(foo.start.unwrap()));
    check("L98", &show(foo.finish.unwrap()));
    check("L99", &(foo.start.unwrap().nanosecond() / 1000));
    check("L100", &(foo.finish.unwrap().nanosecond() / 1000));
}

/// `Foo.columns_hash[name]` of the `foos` table as the database has it.
async fn column(m: &Mig, name: &str) -> loco_orm::migrate::reflect::DbColumn {
    m.db()
        .schema()
        .column("foos", name)
        .await
        .unwrap_or_else(|e| panic!("reflect: {e}"))
        .unwrap_or_else(|| panic!("no column {name}"))
}

/// `create_table(:foos, force: true) { |t| t.time :start, precision: a; t.time :finish, precision: b }`.
async fn time_table(start: u32, finish: u32) -> Mig {
    let mut m = Mig::new().await;
    m.apply(move |s| {
        s.create_table("foos", |t| {
            t.id();
            t.time("start").precision(start);
            t.time("finish").precision(finish);
        });
    })
    .await
    .unwrap_or_else(|e| panic!("create foos: {e}"));
    m
}

async fn dump_foos(m: &Mig) -> String {
    m.db()
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["foos"]))
        .await
        .unwrap_or_else(|e| panic!("dump: {e}"))
        .render()
}

#[tokio::test]
async fn time_precision__test_time_data_type_with_precision() {
    let m = foos(Some(3), Some(6)).await;
    check("L26", &column(&m, "start").await.precision);
    check("L27", &column(&m, "finish").await.precision);
}

#[tokio::test]
async fn time_precision__test_passing_precision_to_time_does_not_set_limit() {
    let m = time_table(3, 6).await;
    check("L73", &column(&m, "start").await.limit);
    check("L74", &column(&m, "finish").await.limit);
}

#[tokio::test]
async fn time_precision__test_schema_dump_includes_time_precision() {
    let m = time_table(4, 6).await;
    let out = dump_foos(&m).await;
    check_match("L109", &out, r#"t\.time\("start"\)\.precision\(4\);"#);
    check_match("L110", &out, r#"t\.time\("finish"\)\.precision\(6\);"#);
}

#[tokio::test]
async fn time_precision__test_time_precision_with_zero_should_be_dumped() {
    // `if current_adapter?(:PostgreSQLAdapter)`: SQLite keeps no precision of its own
    if loco_orm_conformance::oracle::rails_skipped() {
        return;
    }
    let m = time_table(0, 0).await;
    let out = dump_foos(&m).await;
    check_match("L120", &out, r#"t\.time\("start"\)\.precision\(0\);"#);
    check_match("L121", &out, r#"t\.time\("finish"\)\.precision\(0\);"#);
}
