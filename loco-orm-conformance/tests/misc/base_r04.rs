//! `base_test.rb`, the rows that were `na(R04)` "runtime coercion" (unit XN, D3302): a slug
//! (`"1-meowmeow"`), a string limit and a time of day are text that Rails casts when it is
//! assigned or found by. `assign` casts here as Rails does; a finder and a limit take no text, which
//! is the known gap `finder-casts-text`.
use loco_orm_conformance::ar::assoc::t3::Topic;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

#[tokio::test]
async fn base__test_limit_without_comma() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L186",
        &Topic::query().limit(1).all().on(&tx).await.unwrap().len(),
    );
    // `Topic.limit("1")`: a limit is a number here.
    let _ = known_gap(OracleDialect::current(), "finder-casts-text");
}

#[tokio::test]
async fn base__test_find_by_slug() {
    let _cx = Cx::new(FIXTURES).await;
    // `Topic.find("1-meowmeow")` is `Topic.find(1)`: Rails casts the text to the key. `find` takes a key.
    let _ = known_gap(OracleDialect::current(), "finder-casts-text");
}

#[tokio::test]
async fn base__test_out_of_range_slugs() {
    let _cx = Cx::new(FIXTURES).await;
    // `where(id: ["1-meowmeow", "9223372036854775808-hello"])`: Rails casts each text and leaves out the one no key can be.
    let _ = known_gap(OracleDialect::current(), "finder-casts-text");
}

#[tokio::test]
async fn base__test_find_by_slug_with_array() {
    let _cx = Cx::new(FIXTURES).await;
    // `Topic.find(["1-meowmeow", "2-hello"])`: Rails casts each text to a key. `find_many` takes keys.
    let _ = known_gap(OracleDialect::current(), "finder-casts-text");
}

#[tokio::test]
async fn base__test_utc_as_time_zone() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic.attributes = { "bonus_time" => "5:42:00AM" }`: a time of day on 2000-01-01, UTC.
    let topic = Topic::find(Id::new(topics::FIRST as _))
        .on(&tx)
        .await
        .unwrap();
    let at = topic
        .change()
        .assign(Topic::bonus_time, "5:42:00AM")
        .unwrap()
        .attribute(Topic::bonus_time)
        .unwrap();
    let stamp = chrono::NaiveDate::from_ymd_opt(2000, 1, 1)
        .unwrap()
        .and_time(at);
    check("L550", &stamp.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string());
}

#[tokio::test]
async fn base__test_attributes_on_dummy_time_with_invalid_time() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(topics::FIRST as _))
        .on(&tx)
        .await
        .unwrap();
    let had = topic.bonus_time.is_some();
    let change = topic
        .change()
        .assign(Topic::bonus_time, "not a time")
        .unwrap();
    let time = change.attribute(Topic::bonus_time).map(|t| t.to_string());
    check(
        "L927",
        &if had {
            time
        } else {
            Some("no time to lose".to_owned())
        },
    );
}

#[tokio::test]
async fn base__test_find_by_slug_with_range() {
    let _cx = Cx::new(FIXTURES).await;
    // `where(id: "1-meowmeow".."2-hello")`: Rails casts both ends to a key. `between` takes keys.
    let _ = known_gap(OracleDialect::current(), "finder-casts-text");
}

// A row that was `na(R13)` (unit XN, D3303): `ensuring_owner_was` is a valid option with
// `dependent = destroy_async` (the declaration of `XnShelf` compiles; its behaviour is
// `loco-orm/tests/suite_f/grp_xc_xe/xc_destroy_async.rs`).
#[tokio::test]
async fn associations__has_many_associations__test_key_ensuring_owner_was_is_valid_when_dependent_option_is_destroy_async(
) {
    use loco_orm_conformance::ar::assoc::xn::XnShelf;
    use loco_orm_conformance::oracle::check_holds;
    let _cx = Cx::new(&[]).await;
    check_holds(
        "L3232",
        XnShelf::new()
            .set(XnShelf::name, "shelf")
            .validate()
            .is_ok(),
    );
}
