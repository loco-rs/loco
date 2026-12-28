//! `base_test.rb`, the rows that were `na(R04)` "runtime coercion" (unit XN, D3302): a slug
//! (`"1-meowmeow"`), a string limit and a time of day are text that Rails casts when it is
//! assigned or found by; here the cast (`loco_orm::types::cast`, Ruby's `String#to_i` rule) is the
//! step before the typed call.
use loco_orm::types::cast;
use loco_orm_conformance::ar::assoc::t3::Topic;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["topics"];

#[tokio::test]
#[allow(
    clippy::cast_sign_loss,
    reason = "the oracle parses non-numeric limit text to 0; a negative one is never passed"
)]
async fn base__test_limit_without_comma() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let limit = |text: &str| cast::integer(text).unwrap_or(0) as u64;
    check(
        "L185",
        &Topic::query()
            .limit(limit("1"))
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
    check(
        "L186",
        &Topic::query().limit(1).all().on(&tx).await.unwrap().len(),
    );
}

#[tokio::test]
async fn base__test_find_by_slug() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.find("1-meowmeow")`: the key is the text's leading integer.
    let id = cast::integer("1-meowmeow").unwrap();
    check(
        "L585",
        &Topic::find(Id::new(i32::try_from(id).unwrap().into()))
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn base__test_out_of_range_slugs() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `"9223372036854775808-hello"` is past the largest bigint: no row can have that key, so
    // it is left out and only `"1-meowmeow"` (1) is looked for.
    let ids = ["1-meowmeow", "9223372036854775808-hello"]
        .iter()
        .filter_map(|s| cast::integer_for_write(s, 8).ok().flatten());
    let found = Topic::filter(Topic::id.in_list(ids.map(|n| Id::new(n as _))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L589",
        &loco_orm_conformance::ar::assoc::q3::Relation("Topic", found),
    );
}

#[tokio::test]
async fn base__test_find_by_slug_with_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = |slugs: [&str; 2]| -> Vec<Id<Topic>> {
        slugs
            .iter()
            .map(|s| Id::new(cast::integer(s).unwrap() as _))
            .collect()
    };
    let found = Topic::find_many(ids(["1-meowmeow", "2-hello"]))
        .on(&tx)
        .await
        .unwrap();
    check("L593", &found);
    let first = Topic::find_many(ids(["2-hello", "1-meowmeow"]))
        .on(&tx)
        .await
        .unwrap();
    check("L594", &first.first().and_then(|t| t.title.clone()));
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
        .set(Topic::bonus_time, cast::time("5:42:00AM"))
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
        .set(Topic::bonus_time, cast::time("not a time"));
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
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where(id: "1-meowmeow".."2-hello")`: both ends of a text range are cast to the key.
    let id = |slug: &str| Id::<Topic>::new(cast::integer(slug).unwrap());
    let (rows, sql) = capture(
        Topic::filter(Topic::id.between(id("1-meowmeow"), id("2-hello")))
            .all()
            .on(&tx),
    )
    .await;
    check_relation_sql("L598", &sql);
    // `assert_equal` of two relations compares their rows: those of the slugs are those of 1 to 2.
    let numbers = Topic::filter(Topic::id.between(Id::new(1), Id::new(2)));
    let numbers = numbers.all().on(&tx).await.unwrap();
    let rows = rows.unwrap();
    check_held(
        "L598#0",
        &["assert_equal"],
        rows.len() == 2 && rows == numbers,
    );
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
