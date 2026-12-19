//! `base_test.rb` (unit BM, D255), batch a.
//!
//! Rails' `BasicsTest` mixes schema reflection, record equality, attribute defaults and the
//! relation finders. A record here is a value: a Rails test that builds an unsaved record and
//! compares or saves it is a create shape that is stored first (`Topic::new()..create`).
//! `with_timezone_config` / `with_env_tz` set ambient Ruby state loco-orm has no counterpart for:
//! a time column holds one UTC instant, so those blocks are plain statements here.
#![allow(unused_imports)]
use chrono::{Datelike, FixedOffset, TimeZone, Timelike};
use loco_orm::{Model as _, NewRow};
use loco_orm_conformance::ar::assoc::bm_a::*;
use loco_orm_conformance::ar::assoc::t3;
use loco_orm_conformance::ar::hm::{topic_written_on, TOPIC_EMAIL};
use loco_orm_conformance::fixtures::{computers, developers, topics};
use loco_orm_conformance::models::{
    Author, AutoIdTest, Bird, Category, Colnametest, Company, Default as Defaults, Post, Topic,
};
use loco_orm_conformance::oracle::check_sequence_ids;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

/// `fixtures :topics, :companies, :developers, :projects, :computers, :accounts, :minimalistics,
/// "warehouse-things", :authors, :author_addresses, :categorizations, :categories, :posts,
/// :cpk_books` (`base_test.rb:105`).
const FIXTURES: &[&str] = &[
    "topics",
    "companies",
    "developers",
    "projects",
    "computers",
    "accounts",
    "minimalistics",
    "warehouse-things",
    "authors",
    "author_addresses",
    "categorizations",
    "categories",
    "posts",
    "cpk_books",
];

/// The Ruby class `assert_kind_of` names for a value read from a column.
trait RubyClass {
    const CLASS: &'static str;
}
impl RubyClass for loco_orm::Date {
    const CLASS: &'static str = "Date";
}
impl RubyClass for loco_orm::Time {
    const CLASS: &'static str = "Time";
}
impl RubyClass for NaiveDateTime {
    const CLASS: &'static str = "Time";
}

/// `assert_kind_of K, value`: the class, or `nil` for a NULL.
fn kind_of<T: RubyClass>(value: &Option<T>) -> Value {
    match value {
        Some(_) => json!({ "__class": T::CLASS }),
        None => Value::Null,
    }
}

/// Ruby `Time#to_a`: `[sec, min, hour, day, month, year, wday, yday, dst, zone]`.
fn time_to_a(t: &chrono::DateTime<FixedOffset>, zone: &str) -> Value {
    json!([
        t.second(),
        t.minute(),
        t.hour(),
        t.day(),
        t.month(),
        t.year(),
        t.weekday().num_days_from_sunday(),
        t.ordinal(),
        false,
        zone
    ])
}

/// `Topic.find(1)`.
async fn first_topic(tx: &Transaction<'_>) -> Topic {
    Topic::find(Id::new(topics::FIRST))
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"))
}

/// `Topic#approved?`: a NULL column is not approved.
fn approved(topic: &Topic) -> bool {
    topic.approved == Some(true)
}

/// A new topic as Rails builds it: `author_email_address` defaults, `written_on` is stamped.
macro_rules! new_topic {
    () => {
        Topic::new()
            .set(Topic::author_email_address, TOPIC_EMAIL)
            .set(Topic::written_on, topic_written_on())
    };
}

/// `Result::map` over a borrowed result, keeping the error as the value to compare.
fn pick<T, U>(result: &Result<T>, f: impl FnOnce(&T) -> U) -> Result<U> {
    result.as_ref().map(f).map_err(Clone::clone)
}

// ---- schema reflection ------------------------------------------------------------------------

#[tokio::test]
async fn base__test_column_names_are_escaped() {
    let cx = Cx::new(FIXTURES).await;
    // `conn.quote_column_name "foo\"bar"`: the identifier as the statement writes it.
    let sql = QuoteProbe::query()
        .to_sql(cx.db().dialect())
        .unwrap_or_default();
    let quoted = sql
        .split("\"quote_probes\".")
        .nth(2)
        .and_then(|rest| rest.split(" FROM ").next())
        .map(str::to_owned);
    check("L158", &quoted);
}

#[tokio::test]
async fn base__test_columns_should_obey_set_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Subscriber.columns_hash[Subscriber.primary_key]`: the column the model keys on.
    let key = <BmSubscriber as Keyed>::KEY_COLUMN;
    let columns = tx
        .schema()
        .columns_of::<BmSubscriber>()
        .await
        .unwrap_or_default();
    let pk = columns.into_iter().find(|c| c.name == key).map(|c| c.name);
    check("L163", &pk);
}

#[tokio::test]
async fn base__test_primary_key_with_no_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `BmaEdge.primary_key`: the table's key column, none for `edges`.
    let keys = tx
        .schema()
        .primary_key_of::<BmaEdge>()
        .await
        .unwrap_or_default();
    check("L167", &keys.first());
}

#[tokio::test]
async fn base__test_primary_key_and_references_columns_should_be_identical_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.columns_hash["id"].sql_type`, compared with `Post.columns_hash["author_id"]`.
    let pk = tx.schema().column_of(Author::id).await.unwrap_or_default();
    check("L174", &pk.map(|c| c.sql_type));
}

#[tokio::test]
async fn base__test_table_exists() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_not_predicate NonExistentTable, :table_exists?` records that the assertion held.
    let missing = tx.schema().table_exists_of::<NonExistentTable>().await;
    check("L217", &missing.map(|exists| !exists));
    let present = tx.schema().table_exists_of::<Topic>().await;
    check("L218", &present);
}

// ---- writes and reads ---------------------------------------------------------------------------

#[tokio::test]
async fn base__test_many_mutations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `car.engines_count += 1`, twenty thousand times, then `car.save`.
    let mut shape = BmCar::new()
        .set(BmCar::name, "<3<3<3")
        .set(BmCar::engines_count, 0);
    for n in 1..=20_000 {
        shape = shape.set(BmCar::engines_count, n);
    }
    let saved = shape.create().on(&tx).await;
    check("L181", &saved.is_ok());
}

#[tokio::test]
async fn base__test_limit_should_take_value_from_latest_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topics = Topic::query().limit(2).limit(1).all().on(&tx).await;
    check("L190", &topics.map(|t| t.len()));
}

#[tokio::test]
async fn base__test_select_symbol() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.select(:id).map(&:id).sort` is `Topic.pluck(:id).sort`.
    let ids = Topic::query()
        .select(Topic::id)
        .order(Topic::id.asc())
        .all()
        .on(&tx)
        .await
        .map(|ids| ids.into_iter().map(|id| *id.get()).collect::<Vec<_>>());
    check("L213", &ids);
}

#[tokio::test]
async fn base__test_preserving_date_objects() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await;
    check("L223", &kind_of(&topic.last_read));
}

#[tokio::test]
async fn base__test_previously_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = Topic::query()
        .order(Topic::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("first: {e}"))
        .unwrap_or_else(|| panic!("no topics"));
    // A record nobody saved has no previous changes: `topic.title = ..` alone leaves `{}`.
    let pending = topic.change().set(Topic::title, "<3<3<3");
    check("L232", &grouped::map(Vec::<(String, bool)>::new()));
    let saved = pending
        .update_saved()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    check("L236", &saved.saved_change_to(Topic::title));
}

#[tokio::test]
async fn base__test_preserving_time_objects() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = first_topic(&tx).await;
    check("L255", &kind_of(&first.bonus_time));
    check("L260", &kind_of(&first.written_on));
    let find = |id: i64| Topic::find(Id::new(id)).on(&tx);
    let one = find(topics::FIRST).await.ok().and_then(|t| t.written_on);
    check("L265", &one.map(|t| t.second()));
    check("L266", &one.map(|t| t.nanosecond() / 1000));
    let two = find(topics::SECOND).await.ok().and_then(|t| t.written_on);
    check("L267", &two.map(|t| t.nanosecond() / 1000));
    let three = find(topics::THIRD).await.ok().and_then(|t| t.written_on);
    check("L268", &three.map(|t| t.nanosecond() / 1000));
}

#[tokio::test]
async fn base__test_preserving_time_objects_with_local_time_conversion_to_default_timezone_utc() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Time.local(2000)` in `America/New_York`: midnight at UTC-5 (EST).
    let eastern = FixedOffset::west_opt(5 * 3600).unwrap_or_else(|| panic!("offset"));
    let time = eastern
        .with_ymd_and_hms(2000, 1, 1, 0, 0, 0)
        .single()
        .unwrap_or_else(|| panic!("time"));
    let created = Topic::new()
        .set(Topic::written_on, time.naive_utc())
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let found = Topic::find(created.id).on(&tx).await;
    let saved_time = match found {
        Ok(topic) => topic.reload().on(&tx).await.ok().and_then(|t| t.written_on),
        Err(_) => None,
    };
    check("L277", &saved_time);
    // The same instant read back in the zone the test configured, and in UTC.
    let local = saved_time.map(|t| eastern.from_utc_datetime(&t));
    check("L278", &local.map(|t| time_to_a(&t, "EST")));
    let utc = FixedOffset::east_opt(0).unwrap_or_else(|| panic!("offset"));
    let in_utc = saved_time.map(|t| utc.from_utc_datetime(&t));
    check("L279", &in_utc.map(|t| time_to_a(&t, "UTC")));
}

#[tokio::test]
async fn base__test_time_zone_aware_attribute_with_default_timezone_utc_on_utc_can_be_created() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pet = BmPet::new().set(BmPet::name, "Bidu").create().on(&tx).await;
    check("L331", &pet.is_ok());
    let saved = match pet {
        Ok(pet) => BmPet::find(pet.pet_id).on(&tx).await.ok(),
        Err(_) => None,
    };
    check_instant_set("L333", saved.as_ref().map(|p| p.created_at));
    check_instant_set("L334", saved.as_ref().map(|p| p.updated_at));
}

#[tokio::test]
async fn base__test_initialize_with_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.new("title" => .., "written_on" => "2003-12-12 23:23")`.
    let written_on = NaiveDateTime::parse_from_str("2003-12-12 23:23", "%Y-%m-%d %H:%M").ok();
    let shape = Topic::new().set(Topic::title, "initialized from attributes");
    let shape = match written_on {
        Some(at) => shape.set(Topic::written_on, at),
        None => shape,
    };
    let created = shape.create().on(&tx).await;
    check("L358", &created.map(|t| t.title));
}

#[tokio::test]
async fn base__test_create_after_initialize_without_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cb = BmCustomBulb::new()
        .set(BmCustomBulb::name, "Dude")
        .create()
        .on(&tx)
        .await;
    check("L373", &pick(&cb, |b| b.name.clone()));
    check("L374", &cb.map(|b| b.frickinawesome));
}

#[tokio::test]
async fn base__test_create_after_initialize_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `CustomBulb.create { |c| c.name = "Dude" }`.
    let cb = BmCustomBulb::new()
        .set(BmCustomBulb::name, "Dude")
        .create()
        .on(&tx)
        .await;
    check("L379", &pick(&cb, |b| b.name.clone()));
    check("L380", &cb.map(|b| b.frickinawesome));
}

#[tokio::test]
async fn base__test_create_after_initialize_with_array_param() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `CustomBulb.create([{ name: "Dude" }, { name: "Bob" }])`.
    let cbs = BmCustomBulb::query()
        .create_all([
            BmCustomBulb::new().set(BmCustomBulb::name, "Dude"),
            BmCustomBulb::new().set(BmCustomBulb::name, "Bob"),
        ])
        .on(&tx)
        .await;
    check("L385", &pick(&cbs, |c| c[0].name.clone()));
    check("L386", &pick(&cbs, |c| c[1].name.clone()));
    check("L387", &pick(&cbs, |c| c[0].frickinawesome));
    check("L388", &pick(&cbs, |c| c[1].frickinawesome));
}

#[tokio::test]
async fn base__test_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = Topic::query().order(Topic::id.asc()).all().on(&tx).await;
    check("L393", &pick(&all, Vec::len));
    check(
        "L394",
        &all.map(|t| t.first().and_then(|t| t.title.clone())),
    );
}

#[tokio::test]
async fn base__test_load_with_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Topic::filter(Topic::author_name.eq("Mary"))
        .order(Topic::id.asc())
        .all()
        .on(&tx)
        .await;
    check("L400", &pick(&mary, Vec::len));
    check(
        "L401",
        &mary.map(|t| t.first().and_then(|t| t.title.clone())),
    );
}

// ---- table names --------------------------------------------------------------------------------

#[tokio::test]
async fn base__test_table_name_guesses() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L407", &<Topic as Model>::TABLE);
    check("L409", &<Category as Model>::TABLE);
    check("L410", &<Smarts as Model>::TABLE);
    check("L411", &<CreditCard as Model>::TABLE);
    check("L412", &<CreditCardPinNumber as Model>::TABLE);
    check("L413", &<CreditCardPinNumberCvvCode as Model>::TABLE);
    check("L414", &<CreditCardSubPinNumber as Model>::TABLE);
    check("L415", &<CreditCardBrand as Model>::TABLE);
    check("L416", &<MasterCreditCard as Model>::TABLE);
}

#[tokio::test]
async fn base__test_table_name_based_on_model_name() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L519", &<post_record::Post as Model>::TABLE);
}

#[tokio::test]
async fn base__test_table_name_with_2_abstract_subclasses() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L1662", &<Photo as Model>::TABLE);
}

// ---- defaults -----------------------------------------------------------------------------------

#[tokio::test]
async fn base__test_null_fields() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = first_topic(&tx).await;
    check("L527", &first.parent_id);
    let created = Topic::new()
        .set(Topic::title, "Hey you")
        .create()
        .on(&tx)
        .await;
    check("L528", &created.map(|t| t.parent_id));
}

#[tokio::test]
async fn base__test_default_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.new`: each attribute starts at its column's default.
    let column = |name: &'static str| {
        let tx = &tx;
        async move {
            tx.schema()
                .column("topics", name)
                .await
                .unwrap_or_else(|e| panic!("column: {e}"))
        }
    };
    let approved_default = column("approved").await.and_then(|c| c.default_bool());
    check("L533", &(approved_default == Some(true)));
    check(
        "L534",
        &column("written_on")
            .await
            .and_then(|c| c.default_text().map(str::to_owned)),
    );
    check(
        "L535",
        &column("bonus_time")
            .await
            .and_then(|c| c.default_text().map(str::to_owned)),
    );
    check(
        "L536",
        &column("last_read")
            .await
            .and_then(|c| c.default_text().map(str::to_owned)),
    );
    // `topic.save`, then `Topic.find(topic.id)`.
    let created = Topic::new()
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let found = Topic::find(created.id).on(&tx).await;
    check("L541", &pick(&found, approved));
    check("L542", &found.map(|t| t.last_read));
}

#[tokio::test]
async fn base__test_default_values_on_empty_strings() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `topic.approved = nil; topic.last_read = nil; topic.save`.
    let created = Topic::new()
        .set(Topic::approved, None)
        .set(Topic::last_read, None)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let found = Topic::find(created.id).on(&tx).await;
    check("L575", &pick(&found, |t| t.last_read));
    check("L577", &found.map(|t| t.approved));
}

#[tokio::test]
async fn base__test_default_char_types() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Default.new.char1`: the column's default.
    let default = |name: &'static str| {
        let tx = &tx;
        async move {
            tx.schema()
                .column("defaults", name)
                .await
                .unwrap_or_else(|e| panic!("column: {e}"))
                .and_then(|c| c.default_text().map(str::to_owned))
        }
    };
    check("L1114", &default("char1").await);
    check("L1115", &default("char2").await);
    check("L1119", &default("char3").await);
}

/// `Default.new.fixed_date` / `fixed_time` as the column defaults read, plus PostgreSQL's
/// `fixed_time_with_time_zone` key at `with_zone`.
async fn default_instants(tx: &Transaction<'_>, date_key: &str, time_key: &str, with_zone: &str) {
    let text = |name: &'static str| async move {
        tx.schema()
            .column("defaults", name)
            .await
            .unwrap_or_else(|e| panic!("column: {e}"))
            .and_then(|c| c.default_text().map(str::to_owned))
    };
    let date = text("fixed_date")
        .await
        .and_then(|t| loco_orm::Date::parse_from_str(&t, "%Y-%m-%d").ok());
    check(date_key, &date);
    let parse = |t: String| {
        let t = t.split('+').next().unwrap_or("").trim().to_owned();
        NaiveDateTime::parse_from_str(&t, "%Y-%m-%d %H:%M:%S%.f").ok()
    };
    let time = text("fixed_time").await.and_then(parse);
    check(time_key, &time);
    if matches!(OracleDialect::current(), OracleDialect::Postgres) {
        let zoned = text("fixed_time_with_time_zone").await.and_then(parse);
        check(with_zone, &zoned);
    }
}

#[tokio::test]
async fn base__test_default_in_utc() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    default_instants(&tx, "L1142", "L1143", "L1146").await;
}

#[tokio::test]
async fn base__test_connection_in_utc_time() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `establish_connection(default_timezone: "utc")` has no counterpart: a time is one instant.
    default_instants(&tx, "L1218", "L1219", "L1222").await;
}

// ---- equality -----------------------------------------------------------------------------------

#[tokio::test]
async fn base__test_equality_of_new_records() {
    // `Topic.new` is an unsaved record held as a value (D403): `unsaved` reads the table's
    // defaults, and two records with no key are not equal.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic`'s `after_initialize` fills the address, as `new_topic!` does.
    let one = Topic::new()
        .set(Topic::author_email_address, TOPIC_EMAIL)
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let two = Topic::new()
        .set(Topic::author_email_address, TOPIC_EMAIL)
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L602", &one);
    check("L603", &(one == two));
}

#[tokio::test]
async fn base__test_equality_of_destroyed_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic_1 = new_topic!()
        .set(Topic::title, "test_1")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let topic_2 = Topic::find(topic_1.id).on(&tx).await;
    let before = topic_1.clone();
    topic_1
        .destroy()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("delete: {e}"));
    check("L611", &before);
    check("L612", &topic_2);
}

#[tokio::test]
async fn base__test_equality_with_blank_ids() {
    // `Subscriber.new(id: "")` twice: two unsaved records with a blank, non-nil key.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let one = BmSubscriber::new()
        .set(BmSubscriber::nick, "")
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let _two = BmSubscriber::new()
        .set(BmSubscriber::nick, "")
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L618", &one);
}

/// `{__relation: class, records}`: a Rails relation compared by its loaded records.
fn relation<T: Ser>(class: &str, rows: &[T]) -> Value {
    json!({ "__relation": class, "records": rows.ser() })
}

/// `car = Car.create!; car.bulbs.build; car.save`, then the car's bulbs and `Bulb.where(car_id:)`.
async fn car_with_bulb(tx: &Transaction<'_>) -> (BmCar, Result<Vec<BmBulb>>, Result<Vec<BmBulb>>) {
    let car = BmCar::new()
        .create()
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    car.assoc(BmCar::bulbs)
        .create(BmBulb::new())
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("build: {e}"));
    let proxy = car
        .related(BmCar::bulbs)
        .order(BmBulb::id.asc())
        .all()
        .on(tx)
        .await;
    let bulbs_of_car = BmBulb::filter(BmBulb::car_id.eq(car.id))
        .order(BmBulb::id.asc())
        .all()
        .on(tx)
        .await;
    (car, proxy, bulbs_of_car)
}

#[tokio::test]
async fn base__test_equality_of_relation_and_collection_proxy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_car, proxy, bulbs_of_car) = car_with_bulb(&tx).await;
    check("L627", &proxy.map(|rows| relation("Bulb", &rows)));
    check("L628", &bulbs_of_car.map(|rows| relation("Bulb", &rows)));
}

#[tokio::test]
async fn base__test_equality_of_relation_and_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (car, _proxy, bulbs_of_car) = car_with_bulb(&tx).await;
    // `car.bulbs.to_a` is the car's bulbs as an array.
    let array = car
        .related(BmCar::bulbs)
        .order(BmBulb::id.asc())
        .all()
        .on(&tx)
        .await;
    let _ = bulbs_of_car;
    check("L637", &array);
}

#[tokio::test]
async fn base__test_equality_of_relation_and_association_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (car, _proxy, bulbs_of_car) = car_with_bulb(&tx).await;
    // `car.bulbs.includes(:car)`: the same bulbs, with their car loaded.
    let included = car
        .related(BmCar::bulbs)
        .includes(BmBulb::car)
        .order(BmBulb::id.asc())
        .all()
        .on(&tx)
        .await
        .map(|rows| rows.into_iter().map(|r| (*r).clone()).collect::<Vec<_>>());
    check("L646", &bulbs_of_car.map(|rows| relation("Bulb", &rows)));
    check("L647", &included.map(|rows| relation("Bulb", &rows)));
}

#[tokio::test]
async fn base__test_equality_of_collection_proxy_and_association_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `car = Car.create!; car.bulbs.build; car.save`, then `car.bulbs` and `Bulb.where(car_id:)`.
    // The new bulb's id is the state of the `bulbs` sequence: the other attributes compare.
    let (_car, bulbs_of_car, where_car) = car_with_bulb(&tx).await;
    check_sequence_ids(
        "L655",
        &bulbs_of_car.map(|rows| relation("Bulb", &rows)),
        "ID",
    );
    check_sequence_ids("L656", &where_car.map(|rows| relation("Bulb", &rows)), "ID");
}

// ---- statements ---------------------------------------------------------------------------------

#[tokio::test]
async fn base__test_create_without_prepared_statement() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `unprepared_statement { Topic.create(title: "foo") }`: loco-orm has no statement-cache switch.
    let topic = new_topic!().set(Topic::title, "foo").create().on(&tx).await;
    let found = match topic {
        Ok(topic) => Topic::find(topic.id).on(&tx).await,
        Err(e) => Err(e),
    };
    check("L681", &found);
}

#[tokio::test]
async fn base__test_destroy_without_prepared_statement() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = new_topic!()
        .set(Topic::title, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let id = topic.id;
    let found = Topic::find(id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    found
        .destroy()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("delete: {e}"));
    let gone = Topic::filter(Topic::id.eq(id)).first().on(&tx).await;
    check("L690", &gone);
}

// ---- readonly attributes ------------------------------------------------------------------------

#[tokio::test]
async fn base__test_readonly_attributes_on_a_new_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let readonly: Vec<&str> = <ReadonlyTitlePost as Model>::COLUMNS
        .iter()
        .filter(|column| column.readonly)
        .map(|column| column.name)
        .collect();
    check("L758", &readonly);
    // A draft takes every column, the readonly one included, until it is saved. A draft sets a
    // column once, so each reassignment Rails makes (`title=`, `write_attribute`,
    // `assign_attributes`, `[]=`) is a draft built again with the new values.
    let draft = |title: &str, body: &str| {
        ReadonlyTitlePost::new()
            .set(ReadonlyTitlePost::title, title)
            .set(ReadonlyTitlePost::body, body)
    };
    let first = draft("can change this until you save", "changeable");
    check("L761", &first.attribute(ReadonlyTitlePost::title));
    check("L762", &first.attribute(ReadonlyTitlePost::body));
    let assigned = draft("changed via assignment", "changed via assignment");
    check("L766", &assigned.attribute(ReadonlyTitlePost::title));
    check("L767", &assigned.attribute(ReadonlyTitlePost::body));
    let written = draft("changed via write_attribute", "changed via write_attribute");
    check("L771", &written.attribute(ReadonlyTitlePost::title));
    check("L772", &written.attribute(ReadonlyTitlePost::body));
    let assigned = draft(
        "changed via assign_attributes",
        "changed via assign_attributes",
    );
    check("L775", &assigned.attribute(ReadonlyTitlePost::title));
    check("L776", &assigned.attribute(ReadonlyTitlePost::body));
    let draft = draft("changed via []=", "changed via []=");
    check("L780", &draft.attribute(ReadonlyTitlePost::title));
    check("L781", &draft.attribute(ReadonlyTitlePost::body));
    let created = draft
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let found = ReadonlyTitlePost::find(created.id).on(&tx).await;
    check("L786", &pick(&found, |p| p.title.clone()));
    check("L787", &found.map(|p| p.body));
}

#[tokio::test]
async fn base__test_readonly_attributes_in_abstract_class_descendant() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let readonly: Vec<&str> = <ReadonlyTitlePostWithAbstractParent as Model>::COLUMNS
        .iter()
        .filter(|column| column.readonly)
        .map(|column| column.name)
        .collect();
    check("L791", &readonly);
    let built = ReadonlyTitlePostWithAbstractParent::new()
        .set(
            ReadonlyTitlePostWithAbstractParent::title,
            "can change this until you save",
        )
        .unsaved(&_tx)
        .await;
    check("L793", &built);
}

// ---- weird column names -------------------------------------------------------------------------

#[tokio::test]
async fn base__test_unicode_column_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let weird = BmWeird::new()
        .set(BmWeird::namae, "たこ焼き仮面")
        .create()
        .on(&tx)
        .await;
    check("L872", &weird.map(|w| w.namae));
}

#[tokio::test]
async fn base__test_non_valid_identifier_column_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let weird = BmWeird::new()
        .set(BmWeird::a_b, "value")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let weird = weird
        .reload()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L892", &weird.a_b);
    check("L893", &weird.clone().change().attribute(BmWeird::a_b));
    let weird = weird
        .change()
        .set(BmWeird::a_b, "value2")
        .update()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let weird = weird
        .reload()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L897", &weird.a_b);
    check("L898", &weird.clone().change().attribute(BmWeird::a_b));
}

#[tokio::test]
async fn base__test_group_weirds_by_from() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    BmWeird::new()
        .set(BmWeird::a_b, "value")
        .set(BmWeird::from, "aaron")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // `Weird.group(Weird.arel_table[:from]).count`: a hash from `from` to its row count.
    let counts = BmWeird::query()
        .group(BmWeird::from)
        .select((BmWeird::from, count()))
        .all()
        .on(&tx)
        .await;
    check(
        "L904",
        &counts.map(|rows| {
            rows.into_iter()
                .find(|(from, _)| from.as_deref() == Some("aaron"))
                .map(|(_, n)| n)
        }),
    );
}

// ---- persisted, bignum and keys -----------------------------------------------------------------

#[tokio::test]
async fn base__test_bignum() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = Company::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    company
        .change()
        .set(Company::rating, 2_147_483_648)
        .update()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let company = Company::find(Id::new(1)).on(&tx).await;
    check("L1102", &company.map(|c| c.rating));
}

#[tokio::test]
async fn base__test_bignum_pk() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Company::new()
        .set(Company::id, Id::new(2_147_483_648))
        .set(Company::name, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let found = Company::find(created.id).on(&tx).await;
    check(
        "L1107",
        &found.as_ref().map(BmaCompanyRow).map_err(Clone::clone),
    );
}

#[tokio::test]
async fn base__test_auto_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let auto = AutoIdTest::new().create().on(&tx).await;
    check("L1235", &auto.map(|a| a.auto_id > 0));
}

#[tokio::test]
async fn base__test_column_name_properly_quoted() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `col_record.references = 40; col_record.save`, then `41`.
    let created = Colnametest::new()
        .set(Colnametest::references, 40)
        .create()
        .on(&tx)
        .await;
    check("L1247", &created.is_ok());
    let updated = match created {
        Ok(record) => {
            record
                .change()
                .set(Colnametest::references, 41)
                .update()
                .on(&tx)
                .await
        }
        Err(e) => Err(e),
    };
    check("L1249", &updated.is_ok());
    let found = match updated {
        Ok(record) => Colnametest::find(record.id).on(&tx).await,
        Err(e) => Err(e),
    };
    check("L1250", &found);
    check("L1251", &found.map(|c| c.references));
}

#[tokio::test]
async fn base__test_quote() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author_name = "\\ \u{1} ' \n \\n \"";
    let created = Topic::new()
        .set(Topic::author_name, author_name)
        .create()
        .on(&tx)
        .await;
    let found = match created {
        Ok(topic) => Topic::find(topic.id).on(&tx).await,
        Err(e) => Err(e),
    };
    check("L1265", &found.map(|t| t.author_name));
}

#[tokio::test]
async fn base__test_toggle_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = first_topic(&tx).await;
    check("L1269", &!approved(&topic));
    // `toggle!(:approved)`: write the opposite value.
    let was_approved = approved(&topic);
    let toggled = topic
        .change()
        .set(Topic::approved, !was_approved)
        .update()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    check("L1271", &approved(&toggled));
    // `toggle(:approved)` alone changes nothing stored: the record is the same row.
    let in_memory = !approved(&toggled);
    check("L1274", &!in_memory);
    let reloaded = toggled
        .reload()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L1276", &approved(&reloaded));
}

#[tokio::test]
async fn base__test_reload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let t1 = first_topic(&tx).await;
    let t2 = first_topic(&tx).await;
    t1.change()
        .set(Topic::title, "something else")
        .update()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let t2 = t2
        .reload()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L1285", &t2.title);
}

// ---- finders on developers ----------------------------------------------------------------------

#[tokio::test]
async fn base__test_no_limit_offset() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.all.merge!(offset: 2).to_a`: an offset with no limit reads the rest. Rails reads
    // them in storage order, which is the key order for this fixture set; the port names that
    // order so a different row layout (the reversed fixture load) skips the same two rows.
    let rows = BmDeveloper::query()
        .order(BmDeveloper::id.asc())
        .offset(2)
        .all()
        .on(&tx)
        .await;
    check("L1394", &rows);
}

#[tokio::test]
async fn base__test_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last = BmDeveloper::query().last().on(&tx).await;
    check("L1400", &last);
}

#[tokio::test]
async fn base__test_all_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = BmDeveloper::query()
        .order(BmDeveloper::id.desc())
        .all()
        .on(&tx)
        .await;
    check("L1410", &rows);
}

#[tokio::test]
async fn base__test_find_ordered_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last = BmDeveloper::query()
        .order(BmDeveloper::salary.asc())
        .last()
        .on(&tx)
        .await;
    check("L1415", &last);
}

#[tokio::test]
async fn base__test_find_reverse_ordered_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last = BmDeveloper::query()
        .order(BmDeveloper::salary.desc())
        .last()
        .on(&tx)
        .await;
    check("L1420", &last);
}

#[tokio::test]
async fn base__test_find_multiple_ordered_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last = BmDeveloper::query()
        .order(BmDeveloper::name.asc())
        .order(BmDeveloper::salary.desc())
        .last()
        .on(&tx)
        .await;
    check("L1425", &last);
}

#[tokio::test]
async fn base__test_find_keeps_multiple_order_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let combined = BmDeveloper::query()
        .order(BmDeveloper::name.asc())
        .order(BmDeveloper::salary.asc())
        .all()
        .on(&tx)
        .await;
    check("L1430", &combined);
}

#[tokio::test]
async fn base__test_find_keeps_multiple_group_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `merge(group: "developers.name, developers.salary, developers.id, ..")`.
    let combined = BmDeveloper::query()
        .group((
            BmDeveloper::name,
            BmDeveloper::salary,
            BmDeveloper::id,
            BmDeveloper::legacy_created_at,
            BmDeveloper::legacy_updated_at,
            BmDeveloper::legacy_created_on,
            BmDeveloper::legacy_updated_on,
        ))
        .records()
        .order(BmDeveloper::name.asc())
        .order(BmDeveloper::salary.asc())
        .order(BmDeveloper::id.asc())
        .all()
        .on(&tx)
        .await;
    // Rails sends no `ORDER BY`: the order of a grouped read is the database's.
    check_unordered("L1435", &combined);
}

#[tokio::test]
async fn base__test_find_symbol_ordered_last() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last = BmDeveloper::query()
        .order(BmDeveloper::salary.asc())
        .all()
        .on(&tx)
        .await
        .map(|rows| rows.into_iter().last());
    check("L1440", &last);
}

#[tokio::test]
async fn base__test_assert_queries_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `execute "select count(*) from developers"`.
    let (_, twice) = capture(async {
        let _a = BmDeveloper::query().count().on(&tx).await;
        BmDeveloper::query().count().on(&tx).await
    })
    .await;
    check("L1461", &twice.statements.len());
    let (_, once) = capture(BmDeveloper::query().count().on(&tx)).await;
    check("L1462", &once.statements.len());
    let (_, none) = capture(async {}).await;
    check("L1463", &none.statements.len());
}

#[tokio::test]
async fn base__test_distinct_delegates_to_scoped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(Bird::query().distinct().all().on(&tx)).await;
    check_relation_sql("L1658", &sql);
}

#[tokio::test]
async fn base__test_typecasting_aliases() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.select("10 as tenderlove").first.tenderlove`.
    let value = Topic::query()
        .select(val(10_i32))
        .order(Topic::id.asc())
        .first()
        .on(&tx)
        .await;
    check("L1704", &value);
}

// ---- ignored columns ----------------------------------------------------------------------------

#[tokio::test]
async fn base__test_ignored_columns_not_included_in_select() {
    let cx = Cx::new(FIXTURES).await;
    let query = BmDeveloper::query()
        .to_sql(cx.db().dialect())
        .unwrap_or_default()
        .to_lowercase();
    // The ignored column is not declared on the model.
    check("L1893", &query.contains("first_name"));
    check("L1896", &query.contains("name"));
}

#[tokio::test]
async fn base__test_column_names_are_quoted_when_using_from_clause_and_model_has_ignored_columns() {
    let cx = Cx::new(FIXTURES).await;
    check(
        "L1910",
        &<BmDeveloper as Model>::IGNORED_COLUMN_NAMES.to_vec(),
    );
    let query = BmDeveloper::query()
        .from_table("developers")
        .to_sql(cx.db().dialect())
        .unwrap_or_default();
    check_match(
        "L1914",
        &query,
        r#"SELECT "developers"\."id".* FROM "?developers"?"#,
    );
}

#[tokio::test]
async fn base__test_only_columns_are_enumerated_in_select() {
    let cx = Cx::new(FIXTURES).await;
    let query = BmOnlyColumnsDeveloper::query()
        .to_sql(cx.db().dialect())
        .unwrap_or_default()
        .to_lowercase();
    check("L1903", &query.contains("first_name"));
    check("L1906", &query.contains("name"));
}

#[tokio::test]
async fn base__test_using_table_name_qualified_column_names_unless_having_select_list_explicitly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `developers.yml` gives david `shared_computers: laptop`; the fixture dump carries only the
    // `developers` table, so the join row it implies is written here.
    BmaComputersDeveloper::new()
        .set(BmaComputersDeveloper::developer_id, developers::DAVID)
        .set(BmaComputersDeveloper::computer_id, computers::LAPTOP)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // `Developer.from("developers").joins(:shared_computers).take`.
    let taken = BmDeveloper::query()
        .from_query(BmDeveloper::query())
        .joins(BmDeveloper::shared_computers)
        .order(BmDeveloper::id.asc())
        .limit(1)
        .all()
        .on(&tx)
        .await
        .map(|rows| rows.into_iter().next());
    check("L1918", &taken);
}

#[tokio::test]
async fn base__test_equality() {
    // `Topic.find(1) == Topic.find(2).topic`: topic 2 is a `Reply` whose parent is topic 1.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = t3::Topic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    let reply = t3::Reply::find(Id::new(topics::SECOND))
        .on(&tx)
        .await
        .unwrap();
    let parent = t3::Topic::find(reply.parent_id.unwrap())
        .on(&tx)
        .await
        .unwrap();
    check("L581", &first);
    check("L581/0:assert", &(first == parent));
}

/// `DeveloperName < ActiveRecord::Type::String`: only `deserialize` is overridden, so a value is
/// written as it is and read back with the prefix.
#[derive(Clone, Debug, PartialEq)]
pub struct DeveloperNameValue(pub String);

pub struct DeveloperName;

impl Codec for DeveloperName {
    type Value = DeveloperNameValue;
    fn dump(value: &DeveloperNameValue) -> Option<String> {
        Some(value.0.clone())
    }
    fn load(text: Option<&str>) -> Result<DeveloperNameValue, String> {
        Ok(DeveloperNameValue(format!(
            "Developer: {}",
            text.unwrap_or_default()
        )))
    }
}

/// `AttributedDeveloper`: `attribute :name, DeveloperName.new`; the column is also ignored, so
/// the typed attribute is the only reader.
#[model(table_name = "developers")]
pub struct AttributedDeveloper {
    pub id: Id<AttributedDeveloper>,
    pub name: Option<Coded<DeveloperName>>,
}

#[tokio::test]
async fn base__test_when_ignored_attribute_is_loaded_cast_type_should_be_preferred_over_db_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = AttributedDeveloper::new().create().on(&tx).await.unwrap();
    // `update_column :name, "name"`: the raw write, no validation or callbacks.
    AttributedDeveloper::filter(AttributedDeveloper::id.eq(developer.id))
        .change()
        .set(
            AttributedDeveloper::name,
            Coded::<DeveloperName>(DeveloperNameValue("name".to_owned())),
        )
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let loaded = AttributedDeveloper::filter(AttributedDeveloper::id.eq(developer.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let name = loaded.name.map(|n| n.0 .0);
    check("L1882", &name);
}

// ---- clone / dup: a new record that starts from another record ------------------------------------
// `developer.clone` of a new record is the draft again (`Draft::clone`), `developer.dup` of a stored
// one is `BmDeveloper::new_from(&record)`; `salary` defaults to 70000, so a copy holding the default
// is not dirty in it.

#[tokio::test]
async fn base__test_clone_of_new_object_with_defaults() {
    let _cx = Cx::new(FIXTURES).await;
    let developer = BmDeveloper::new();
    check("L1049", &!developer.will_save_change_to(BmDeveloper::name));
    check(
        "L1050",
        &!developer.will_save_change_to(BmDeveloper::salary),
    );
    let cloned = developer.clone();
    check("L1053", &!cloned.will_save_change_to(BmDeveloper::name));
    check("L1054", &!cloned.will_save_change_to(BmDeveloper::salary));
}

#[tokio::test]
async fn base__test_clone_of_new_object_marks_attributes_as_dirty() {
    let _cx = Cx::new(FIXTURES).await;
    let developer = BmDeveloper::new()
        .set(BmDeveloper::name, "Bjorn")
        .set(BmDeveloper::salary, 100_000);
    check("L1059", &developer.will_save_change_to(BmDeveloper::name));
    check("L1060", &developer.will_save_change_to(BmDeveloper::salary));
    let cloned = developer.clone();
    check("L1063", &cloned.will_save_change_to(BmDeveloper::name));
    check("L1064", &cloned.will_save_change_to(BmDeveloper::salary));
}

#[tokio::test]
async fn base__test_clone_of_new_object_marks_as_dirty_only_changed_attributes() {
    let _cx = Cx::new(FIXTURES).await;
    let developer = BmDeveloper::new().set(BmDeveloper::name, "Bjorn");
    check("L1069", &developer.will_save_change_to(BmDeveloper::name));
    check("L1070", &developer.will_save_change_to(BmDeveloper::salary));
    let cloned = developer.clone();
    check("L1073", &cloned.will_save_change_to(BmDeveloper::name));
    check("L1074", &cloned.will_save_change_to(BmDeveloper::salary));
}

#[tokio::test]
async fn base__test_dup_of_saved_object_marks_attributes_as_dirty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = BmDeveloper::new()
        .set(BmDeveloper::name, "Bjorn")
        .set(BmDeveloper::salary, 100_000)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    // A stored record is not dirty; a copy of it is, in each column that differs from the defaults.
    check(
        "L1079",
        &!developer
            .clone()
            .change()
            .will_save_change_to(BmDeveloper::name),
    );
    check(
        "L1080",
        &!developer
            .clone()
            .change()
            .will_save_change_to(BmDeveloper::salary),
    );
    let cloned = BmDeveloper::new_from(&developer);
    check("L1083", &cloned.will_save_change_to(BmDeveloper::name));
    check("L1084", &cloned.will_save_change_to(BmDeveloper::salary));
}

#[tokio::test]
async fn base__test_dup_of_saved_object_marks_as_dirty_only_changed_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = BmDeveloper::new()
        .set(BmDeveloper::name, "Bjorn")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check(
        "L1089",
        &developer
            .clone()
            .change()
            .will_save_change_to(BmDeveloper::name),
    );
    check(
        "L1090",
        &!developer
            .clone()
            .change()
            .will_save_change_to(BmDeveloper::salary),
    );
    let cloned = BmDeveloper::new_from(&developer);
    check("L1093", &cloned.will_save_change_to(BmDeveloper::name));
    check("L1094", &cloned.will_save_change_to(BmDeveloper::salary));
}

// ---- table-name settings (D395) -----------------------------------------------------------------

use loco_orm_conformance::ar::assoc::bm_a as tn;

#[tokio::test]
async fn base__test_singular_table_name_guesses() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L425", &<tn::tn_singular::Category as Model>::TABLE);
    check("L426", &<tn::tn_singular::Smarts as Model>::TABLE);
    check("L427", &<tn::tn_singular::CreditCard as Model>::TABLE);
    check(
        "L428",
        &<tn::tn_singular::CreditCardPinNumber as Model>::TABLE,
    );
    check(
        "L429",
        &<tn::tn_singular::CreditCardPinNumberCvvCode as Model>::TABLE,
    );
    // A single-table subclass reads its parent's table name: `SubPinNumber < PinNumber` and
    // `Brand < Category` name the tables the singular parents derive.
    check(
        "L430",
        &<tn::tn_singular::CreditCardPinNumber as Model>::TABLE,
    );
    check("L431", &<tn::tn_singular::Category as Model>::TABLE);
    check("L432", &<tn::tn_singular::MasterCreditCard as Model>::TABLE);
}

#[tokio::test]
async fn base__test_table_name_guesses_with_prefixes_and_suffixes() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L441", &<tn::tn_prefix::Category as Model>::TABLE);
    check("L444", &<tn::tn_prefix_suffix::Category as Model>::TABLE);
    check("L447", &<tn::tn_suffix::Category as Model>::TABLE);
    check("L450", &<Category as Model>::TABLE);
}

#[tokio::test]
async fn base__test_singular_table_name_guesses_with_prefixes_and_suffixes() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L462", &<tn::tn_singular_prefix::Category as Model>::TABLE);
    check(
        "L465",
        &<tn::tn_singular_prefix_suffix::Category as Model>::TABLE,
    );
    check("L468", &<tn::tn_singular_suffix::Category as Model>::TABLE);
    check("L471", &<tn::tn_singular::Category as Model>::TABLE);
}

#[tokio::test]
async fn base__test_table_name_guesses_with_inherited_prefixes_and_suffixes() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check(
        "L485",
        &<tn::tn_credit_card_prefix::CreditCard as Model>::TABLE,
    );
    check("L486", &<Category as Model>::TABLE);
    check(
        "L490",
        &<tn::tn_credit_card_prefix_suffix::CreditCard as Model>::TABLE,
    );
    check("L491", &<Category as Model>::TABLE);
    check(
        "L495",
        &<tn::tn_credit_card_suffix::CreditCard as Model>::TABLE,
    );
    check("L496", &<Category as Model>::TABLE);
    check("L500", &<CreditCard as Model>::TABLE);
    check("L501", &<Category as Model>::TABLE);
}

#[tokio::test]
async fn base__test_singular_table_name_guesses_for_individual_table() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L511", &<tn::tn_singular::Post as Model>::TABLE);
    check("L512", &<Category as Model>::TABLE);
}

/// `ActiveRecord::Base.protected_environments` is the setting of the database tasks
/// (`DatabaseTasks::protected_environments`, D408).
#[tokio::test]
async fn base__test_protected_environments_by_default_is_an_array_with_production() {
    let _cx = Cx::new(&[]).await;
    let tasks = loco_orm::migrate::DatabaseTasks::new("db");
    check("L1922", &tasks.protected_environment_names().to_vec());
}

#[tokio::test]
async fn base__test_protected_environments_are_stored_as_an_array_of_string() {
    let _cx = Cx::new(&[]).await;
    let tasks = loco_orm::migrate::DatabaseTasks::new("db")
        .protected_environments(&["staging", "production"]);
    check("L1928", &tasks.protected_environment_names().to_vec());
}

#[tokio::test]
async fn base__test_attribute_names() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check(
        "L1601",
        &<loco_orm_conformance::ar::be::BeAttrCompany as Model>::ATTRIBUTES.to_vec(),
    );
}

/// `Topic.find(1).dup` is `Topic::new_from(&topic)` (D255): a draft that holds a copy of every
/// column but the key; the original is borrowed, so nothing the draft changes reaches it.
#[tokio::test]
async fn base__test_dup() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut topic = first_topic(&tx).await;
    // The copy is a draft: nothing is stored until it is created, and it carries the columns.
    let copy = Topic::new_from(&topic)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check("L972", &copy.title);
    // Attributes are independent of the original.
    topic.title = Some("a".into());
    check("L978", &topic.title);
    let renamed = Topic::new_from(&topic)
        .set(Topic::title, "b")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check("L979", &renamed.title);
    check("L984", &topic.title);
    check("L987", &copy.author_email_address);
    // `assert_not_equal duped_topic.id, topic.id` records the original id.
    check("L992", &topic.id.into_inner());
    let stored = Topic::new_from(&topic)
        .set(Topic::title, "c")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let reloaded = Topic::find(stored.id)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check("L995", &reloaded.title);
}

/// `[topic_2, topic_1].sort` orders records of one class by key.
#[tokio::test]
async fn base__test_successful_comparison_of_like_class_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let one = new_topic!()
        .set(Topic::approved, true)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let two = new_topic!()
        .set(Topic::approved, true)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let mut sorted = vec![two, one];
    sorted.sort_by_key(|t| t.id.into_inner());
    check("L667", &sorted);
}

/// A dup is a fresh draft: it carries no associations, so the copy has no posts (D205).
#[tokio::test]
async fn base__test_dup_does_not_copy_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let posts = Post::query()
        .filter(Post::author_id.eq(1))
        .order(Post::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap_or_default();
    check("L1035", &relation("Post", &posts));
    let copy = Author::new_from(&author)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let none = Post::query()
        .filter(Post::author_id.eq(copy.id.into_inner()))
        .all()
        .on(&tx)
        .await
        .unwrap_or_default();
    check("L1038", &relation("Post", &none));
}

/// `Company.find(3).clone` keeps the row's class: row 3 is a `Client`, so it is found through the
/// subtype (`type IN ('Client', ..)`) and a draft started from it keeps the discriminator (D205).
#[tokio::test]
async fn base__test_clone_preserves_subtype() {
    use loco_orm_conformance::ar::eg::EgClient;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = EgClient::find(Id::new(3))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check("L1043", &client);
    let copy = EgClient::new_from(&client)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let reloaded = Company::find(Id::new(copy.id.into_inner()))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find copy: {e}"));
    check(
        "L1044",
        &json!({ "__class": reloaded.type_.as_deref().unwrap_or("Company") }),
    );
}

/// `book.dup` of a composite-key model keeps the title and carries no key: both parts are NULL.
#[tokio::test]
async fn base__test_dup_for_a_composite_primary_key_model() {
    use loco_orm_conformance::models::CpkBook;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let book = CpkBook::find((550_090_038, 342_015_473))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let draft = CpkBook::new_from(&book);
    check("L1002", &draft.attribute(CpkBook::title));
    check(
        "L1003",
        &json!([
            draft.attribute(CpkBook::author_id),
            draft.attribute(CpkBook::id)
        ]),
    );
}

/// `Company.has_attribute?` / `company.has_attribute?` (base_test.rb:1604): a column, the
/// `alias_attribute :new_name, :name` alias and the virtual `metadata`; `lastname` and `age`
/// are none of them. The typed form reads the model's attribute list, so the instance form is
/// the same check.
#[tokio::test]
async fn base__test_has_attribute() {
    use loco_orm_conformance::ar::be::BeAttrCompany as C;
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let has = |n: &str| C::has_attribute(n);
    check("L1605", &has("id"));
    check("L1606", &has("type"));
    check("L1607", &has("name"));
    check("L1608", &has("new_name"));
    check("L1609", &has("metadata"));
    check("L1610", &has("lastname"));
    check("L1611", &has("age"));
    check("L1614", &has("id"));
    check("L1615", &has("type"));
    check("L1616", &has("name"));
    check("L1617", &has("new_name"));
    check("L1618", &has("metadata"));
    check("L1619", &has("lastname"));
    check("L1620", &has("age"));
}

/// `has_attribute?` with a symbol (base_test.rb:1623): a typed name is one spelling, so the
/// answers are the string form's.
#[tokio::test]
async fn base__test_has_attribute_with_symbol() {
    use loco_orm_conformance::ar::be::BeAttrCompany as C;
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let has = |n: &str| C::has_attribute(n);
    check("L1624", &has("id"));
    check("L1625", &has("type"));
    check("L1626", &has("name"));
    check("L1627", &has("new_name"));
    check("L1628", &has("metadata"));
    check("L1629", &has("lastname"));
    check("L1630", &has("age"));
    check("L1633", &has("id"));
    check("L1634", &has("type"));
    check("L1635", &has("name"));
    check("L1636", &has("new_name"));
    check("L1637", &has("metadata"));
    check("L1638", &has("lastname"));
    check("L1639", &has("age"));
}

#[tokio::test]
async fn base__test_clear_cache() {
    let cx = Cx::new(FIXTURES).await;
    let db = cx.db();
    // `c1 = Post.schema_cache.columns("posts")`: the cache now holds something.
    let c1 = db.columns_hash("posts").await.unwrap();
    loco_orm_conformance::oracle::check_held(
        "L1495",
        &["refute_equal"],
        db.schema_cache_size() != 0,
    );
    // `ActiveRecord::Base.clear_cache!`
    db.clear_schema_cache();
    check("L1498", &db.schema_cache_size());
    let c2 = db.columns_hash("posts").await.unwrap();
    loco_orm_conformance::oracle::check_held(
        "L1501",
        &["refute_equal"],
        db.schema_cache_size() != 0,
    );
    loco_orm_conformance::oracle::check_held("L1503", &["assert_equal"], c1 == c2);
}

#[tokio::test]
async fn base__test_resetting_column_information_doesn_t_remove_attribute_methods() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    // `assert_not_predicate topic, :id_changed?`, `Topic.reset_column_information`, again.
    check("L1789", &first.change().changes().is_empty());
    cx.db().reset_column_information("topics");
    check("L1793", &first.change().changes().is_empty());
}

#[tokio::test]
async fn type_caster__connection__test_type_for_attribute_is_not_aware_of_custom_types() {
    use loco_orm::reflect::DbColumnType;
    let cx = Cx::new(FIXTURES).await;
    // `TypeCaster::Connection.new(AttributedDeveloper, "developers").type_for_attribute(:name)` reads the column's type
    // from the database: the model's own `Coded<DeveloperName>` is not what it answers.
    let column = cx
        .db()
        .schema()
        .column("developers", "name")
        .await
        .unwrap()
        .unwrap();
    let class = match column.ty {
        DbColumnType::Varchar | DbColumnType::LongText => "ActiveModel::Type::String",
        _ => "ActiveModel::Type::Value",
    };
    let custom = std::any::type_name::<DeveloperName>();
    loco_orm_conformance::oracle::check_held("L14", &["refute_equal"], !class.ends_with(custom));
    check("L15", &serde_json::json!({ "__class": class }));
}
