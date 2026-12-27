//! Rows of `boolean_test.rb`, `date_test.rb` and `date_time_test.rb` that were `na(R04)`
//! "runtime coercion" (unit XN, D3302): Rails casts the value assigned to an attribute; loco-orm's
//! setters are typed, so the cast (`loco_orm::types::cast`, Rails' rules for text) comes first and
//! the typed value is what is assigned, stored and found.
use loco_orm::types::{cast, Attr};
use loco_orm::zone::{with_zone, TimeZone, ZonedAttr};
use loco_orm_conformance::models::{Boolean, Task, Topic};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn boolean__test_boolean_cast_from_string() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let blank = Boolean::new()
        .set(Boolean::value, cast::boolean(""))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let zero = Boolean::new()
        .set(Boolean::value, cast::boolean("0"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let one = Boolean::new()
        .set(Boolean::value, cast::boolean("1"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L31", &Boolean::find(blank.id).on(&tx).await.unwrap().value);
    check(
        "L32",
        &(Boolean::find(zero.id).on(&tx).await.unwrap().value != Some(true)),
    );
    check(
        "L33",
        &(Boolean::find(one.id).on(&tx).await.unwrap().value == Some(true)),
    );
}

#[tokio::test]
async fn boolean__test_find_by_boolean_string() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let b_false = Boolean::new()
        .set(Boolean::value, cast::boolean("false"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let b_true = Boolean::new()
        .set(Boolean::value, cast::boolean("true"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found =
        |text: &str| Boolean::find_by(Boolean::value.eq(cast::boolean(text).unwrap())).on(&tx);
    check("L40", &found("false").await.unwrap());
    check("L41", &found("true").await.unwrap());
    let _ = (b_false, b_true);
}

#[tokio::test]
async fn boolean__test_find_by_falsy_boolean_symbol() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `ActiveModel::Type::Boolean::FALSE_VALUES`, each as a value and as a symbol in `find_by`.
    // `false, 0, "0", :"0", "f", :f, "F", :F, "false", :false, "FALSE", :FALSE, "off", :off, "OFF", :OFF`
    // as the text `find_by` is given (`value.to_s`).
    for text in [
        "false", "0", "0", "0", "f", "f", "F", "F", "false", "false", "FALSE", "FALSE", "off",
        "off", "OFF", "OFF",
    ] {
        let value = cast::boolean(text);
        let b_false = Boolean::new()
            .set(Boolean::value, value)
            .create()
            .on(&tx)
            .await
            .unwrap();
        check("L48", &(b_false.value != Some(true)));
        let found = Boolean::filter(Boolean::id.eq(b_false.id))
            .filter(Boolean::value.eq(cast::boolean(text).unwrap()))
            .first()
            .on(&tx)
            .await
            .unwrap();
        check("L49", &found);
    }
}

#[tokio::test]
async fn date__test_date_with_time_value() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Time.new(2016, 05, 11, 19, 0, 0)` assigned to a date attribute is the date of the time.
    let time = chrono::NaiveDate::from_ymd_opt(2016, 5, 11).unwrap();
    let day = time.and_hms_opt(19, 0, 0).unwrap().date();
    let topic = Topic::new()
        .set(Topic::author_email_address, "test@test.com".to_owned())
        .set(Topic::last_read, day)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Topic::find_by(Topic::last_read.eq(day))
        .on(&tx)
        .await
        .unwrap();
    if found.as_ref().map(|t| t.id) != Some(topic.id) {
        panic!("another topic was found: {found:?}");
    }
    check("L10", &found);
}

#[tokio::test]
async fn date__test_date_with_string_value() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `"2016-05-11 19:00:00"` cast to a date: the day.
    let day = cast::date("2016-05-11 19:00:00").unwrap();
    let topic = Topic::new()
        .set(Topic::author_email_address, "test@test.com".to_owned())
        .set(Topic::last_read, day)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Topic::find_by(Topic::last_read.eq(day))
        .on(&tx)
        .await
        .unwrap();
    if found.as_ref().map(|t| t.id) != Some(topic.id) {
        panic!("another topic was found: {found:?}");
    }
    check("L16", &found);
}

#[tokio::test]
async fn date_time__test_assign_empty_date_time() {
    let _cx = Cx::new(&[]).await;
    // `task.starting = ""`, `task.ending = nil`.
    let task = Task::new()
        .set(Task::starting, cast::datetime("").map(|t| t.naive_utc()))
        .set(Task::ending, None);
    check("L51", &task.attribute(Task::starting));
    check("L52", &task.attribute(Task::ending));
}

/// `tasks` with `starting` time-zone aware (`time_zone_aware_attributes`).
#[model(table_name = "tasks")]
pub struct ZonedTask {
    pub id: Id<ZonedTask>,
    pub starting: Option<Attr<ZonedAttr>>,
}

#[tokio::test]
async fn date_time__test_assign_bad_date_time_with_timezone() {
    let _cx = Cx::new(&[]).await;
    let pacific = TimeZone::named("Pacific Time (US & Canada)").unwrap();
    with_zone(pacific, async {
        // `"2014-07-01T24:59:59GMT"`: hour 24 is not a time.
        let task = ZonedTask::new().set(
            ZonedTask::starting,
            Attr::cast("2014-07-01T24:59:59GMT").unwrap(),
        );
        let starting = task.attribute(ZonedTask::starting);
        check("L59", &starting.map(|t| t.0.to_rails_string()));
        // The type's own cast of the same text, for a column that is not zone-aware.
        if cast::datetime("2014-07-01T24:59:59GMT").is_some() {
            panic!("hour 24 was cast to a time");
        }
        if cast::datetime("2014-07-01T23:59:59GMT").is_none() {
            panic!("hour 23 was not cast to a time");
        }
    })
    .await;
}

#[tokio::test]
async fn date_time__test_assign_empty_date() {
    let _cx = Cx::new(&[]).await;
    let topic = Topic::new().set(Topic::last_read, cast::date(""));
    check("L66", &topic.attribute(Topic::last_read));
}

#[tokio::test]
async fn date_time__test_assign_empty_time() {
    let _cx = Cx::new(&[]).await;
    // `topic.bonus_time = ""`: a blank string is nil for a time too.
    let topic = Topic::new().set(Topic::bonus_time, cast::time(""));
    check("L72", &topic.attribute(Topic::bonus_time));
}

#[tokio::test]
async fn date_time__test_date_time_with_string_value_with_subsecond_precision() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let at = cast::datetime("2017-07-04 14:19:00.5").unwrap().naive_utc();
    let topic = Topic::new()
        .set(Topic::author_email_address, "test@test.com".to_owned())
        .set(Topic::written_on, at)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Topic::find_by(Topic::written_on.eq(at))
        .on(&tx)
        .await
        .unwrap();
    if found.as_ref().map(|t| t.id) != Some(topic.id) {
        panic!("another topic was found: {found:?}");
    }
    check("L86", &found);
}

#[tokio::test]
async fn date_time__test_date_time_with_string_value_with_non_iso_format() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let at = cast::datetime("04/07/2017 2:19pm").unwrap().naive_utc();
    let topic = Topic::new()
        .set(Topic::author_email_address, "test@test.com".to_owned())
        .set(Topic::written_on, at)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = Topic::find_by(Topic::written_on.eq(at))
        .on(&tx)
        .await
        .unwrap();
    if found.as_ref().map(|t| t.id) != Some(topic.id) {
        panic!("another topic was found: {found:?}");
    }
    check("L92", &found);
}

#[tokio::test]
async fn date__test_assign_valid_dates() {
    // `Topic.new("last_read(1i)" => .., "last_read(2i)" => .., "last_read(3i)" => ..)` is
    // `multiparameter::assign_date` (unit XP, D3507, coordinator ruling).
    let _cx = Cx::new(&[]).await;
    let parts = |d: [i32; 3]| {
        vec![
            ("last_read(1i)", d[0].to_string()),
            ("last_read(2i)", d[1].to_string()),
            ("last_read(3i)", d[2].to_string()),
        ]
    };
    for valid in [[2007, 11, 30], [1993, 2, 28], [2008, 2, 29]] {
        let last_read = loco_orm::multiparameter::assign_date("last_read", parts(valid));
        check("L26", &last_read.ok());
    }
    // An impossible day rolls over as Ruby's `Time.local` does (2007-11-31 is 2007-12-01): no
    // error.
    for (n, invalid) in [[2007, 11, 31], [1993, 2, 29], [2007, 2, 29]]
        .into_iter()
        .enumerate()
    {
        let last_read = loco_orm::multiparameter::assign_date("last_read", parts(invalid));
        let raised_nothing = last_read.is_ok();
        check(
            &format!("L30#{n}/0:assert_equal"),
            &last_read.ok().flatten(),
        );
        loco_orm_conformance::oracle::check_holds(&format!("L30#{n}"), raised_nothing);
    }
}
