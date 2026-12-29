//! `base_test.rb` (unit BM, D255), batch a.
//!
//! Rails' `BasicsTest` mixes schema reflection, record equality, attribute defaults and the
//! relation finders. A record here is a value: a Rails test that builds an unsaved record and
//! compares or saves it is a create shape that is stored first (`Topic::new()..create`).
//! `with_timezone_config` / `with_env_tz` set ambient Ruby state loco-orm has no counterpart for:
//! a time column holds one UTC instant, so those blocks are plain statements here.
#![allow(unused_imports)]
use chrono::{Datelike, FixedOffset, TimeZone, Timelike};
use loco_orm::msgpack::wire::{MessagePackRecord, RailsYaml};
use loco_orm::types::Bind;
use loco_orm::Build;
use loco_orm::{Model as _, NewRow};
use loco_orm_conformance::ar;
use loco_orm_conformance::ar::assoc::bm_a::*;
use loco_orm_conformance::ar::assoc::t3;
use loco_orm_conformance::ar::hm::{topic_written_on, TOPIC_EMAIL};
use loco_orm_conformance::fixtures::{computers, developers, topics};
use loco_orm_conformance::models::{
    Author, AutoIdTest, Bird, Category, Colnametest, Company, Default as Defaults, Post, Topic,
};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::oracle::{check_held, check_sequence_ids, inheritance_gap, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::{record, Ser};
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
#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn kind_of<T: RubyClass>(value: &Option<T>) -> Value {
    match value {
        Some(_) => json!({ "__class": T::CLASS }),
        None => Value::Null,
    }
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
    let reference = tx
        .schema()
        .column_of(Post::author_id)
        .await
        .unwrap_or_default();
    let same = reference.filter(|r| pk.is_some_and(|c| c.sql_type == r.sql_type));
    check("L174", &same.map(|c| c.sql_type));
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
    for _ in 0..20_000 {
        let count = shape.attribute(BmCar::engines_count).unwrap_or(0);
        shape = shape.set(BmCar::engines_count, count + 1);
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
    // A title that is set and not saved is no previous change.
    let mut topic = loco_orm::write::tracked::Tracked::new(topic);
    topic.set(Topic::title, "<3<3<3");
    let previous = topic.previous_changes().iter();
    check(
        "L232",
        &grouped::map(previous.map(|(name, ..)| ((*name).to_owned(), true))),
    );
    let saved = topic
        .change()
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
    let topic = shape.unsaved(&tx).await.unwrap();
    check("L358", &topic.get(Topic::title));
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

/// Why the table names of `SubPinNumber < PinNumber` and `Brand < Category` are not checked (D6313).
const PARENTS_TABLE: &str =
    "a model does not inherit: a single-table subclass spells its parent's table, so there is no guess to check";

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
    unchecked("L414", &["assert_equal"], PARENTS_TABLE);
    unchecked("L415", &["assert_equal"], PARENTS_TABLE);
    check("L416", &<MasterCreditCard as Model>::TABLE);
}

#[tokio::test]
async fn base__test_table_name_based_on_model_name() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L519", &<post_record::Post as Model>::TABLE);
}

/// `def k.table_name; super + "ks"; end` on a class named `Foo`: the table name made from the class
/// name, with more text after it.
#[model(table_suffix = "ks")]
pub struct Foo {
    pub id: Id<Foo>,
}

#[tokio::test]
async fn base__test_set_table_name_with_inheritance() {
    let _cx = Cx::new(&[]).await;
    check("L1362", &<Foo as Model>::TABLE);
}

/// `Photo < PhotoAbstract < ActiveRecord::Base`. A model has no parent, so that the abstract classes add nothing to the
/// name is the known gap (D6313). What is checked is the name guessed from the model's own.
#[tokio::test]
async fn base__test_table_name_with_2_abstract_subclasses() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    check("L1662", &<Photo as Model>::TABLE);
    let _ = inheritance_gap();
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
    let topic = Topic::new()
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L533", &(topic.get(Topic::approved) == Some(true)));
    check("L534", &topic.get(Topic::written_on));
    check("L535", &topic.get(Topic::bonus_time));
    check("L536", &topic.get(Topic::last_read));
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

/// `Default`: the columns of `defaults` with a text as default.
#[model(table_name = "defaults")]
pub struct CharDefault {
    pub id: Id<CharDefault>,
    pub char1: Option<String>,
    pub char2: Option<String>,
    pub char3: Option<String>,
}

#[tokio::test]
async fn base__test_default_char_types() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let default = CharDefault::new().unsaved(&tx).await.unwrap();
    check("L1114", &default.get(CharDefault::char1));
    check("L1115", &default.get(CharDefault::char2));
    check("L1119", &default.get(CharDefault::char3));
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
    let destroyed = topic_1
        .destroy_saved()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("delete: {e}"));
    let topic_1 = destroyed.into_record();
    // The destroyed record still equals the one read before, whichever side it stands on.
    let topic_2 = topic_2.unwrap_or_else(|e| panic!("find: {e}"));
    check("L611", &(topic_2 == topic_1).then_some(&topic_1));
    check("L612", &(topic_1 == topic_2).then_some(&topic_2));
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
    let two = BmSubscriber::new()
        .set(BmSubscriber::nick, "")
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L618", &(one == two).then_some(&two));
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
    loco_orm::Graph::of(&car)
        .has_many(BmCar::bulbs, BmBulb::new())
        .save()
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("save: {e}"));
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
    let same =
        bulbs_of_car.map(|rows| rows.ser()).ok() == array.as_ref().map(|rows| rows.ser()).ok();
    check("L637", &array.ok().filter(|_| same));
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
    // `car = Car.create!; car.bulbs.build; car.save`, then `car.bulbs` and `car.bulbs.includes(:car)`.
    // The new bulb's id is the state of the `bulbs` sequence: the other attributes compare.
    let (car, bulbs, _where_car) = car_with_bulb(&tx).await;
    let bulbs = bulbs.map(|rows| relation("Bulb", &rows));
    let included = car
        .related(BmCar::bulbs)
        .includes(BmBulb::car)
        .order(BmBulb::id.asc())
        .all()
        .on(&tx)
        .await
        .map(|rows| {
            let rows: Vec<_> = rows.into_iter().map(|r| (*r).clone()).collect();
            relation("Bulb", &rows)
        });
    let same = bulbs.as_ref().ok() == included.as_ref().ok();
    check_sequence_ids("L655", &bulbs, "ID");
    check_sequence_ids("L656", &included.ok().filter(|_| same), "ID");
}

// ---- statements ---------------------------------------------------------------------------------

#[tokio::test]
async fn base__test_create_without_prepared_statement() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `unprepared_statement { Topic.create(title: "foo") }`
    let topic = cx
        .db()
        .unprepared_statement(async {
            let title = if cx.db().prepared_statements_enabled() {
                "prepared"
            } else {
                "foo"
            };
            new_topic!().set(Topic::title, title).create().on(&tx).await
        })
        .await;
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
    // `unprepared_statement { Topic.find(topic.id).destroy }`
    cx.db()
        .unprepared_statement(async {
            if cx.db().prepared_statements_enabled() {
                return; // and the topic stays
            }
            let found = Topic::find(id)
                .on(&tx)
                .await
                .unwrap_or_else(|e| panic!("find: {e}"));
            found
                .destroy()
                .on(&tx)
                .await
                .unwrap_or_else(|e| panic!("delete: {e}"));
        })
        .await;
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
    // A draft takes every column, the readonly one included, until it is saved; each way Rails has to
    // assign again (`title=`, `write_attribute`, `assign_attributes`, `[]=`) is another `set`.
    let assign = |draft: Build<ReadonlyTitlePost>, value: &str| {
        draft
            .set(ReadonlyTitlePost::title, value)
            .set(ReadonlyTitlePost::body, value)
    };
    let first = ReadonlyTitlePost::new()
        .set(ReadonlyTitlePost::title, "can change this until you save")
        .set(ReadonlyTitlePost::body, "changeable");
    check("L761", &first.attribute(ReadonlyTitlePost::title));
    check("L762", &first.attribute(ReadonlyTitlePost::body));
    let assigned = assign(first, "changed via assignment");
    check("L766", &assigned.attribute(ReadonlyTitlePost::title));
    check("L767", &assigned.attribute(ReadonlyTitlePost::body));
    let written = assign(assigned, "changed via write_attribute");
    check("L771", &written.attribute(ReadonlyTitlePost::title));
    check("L772", &written.attribute(ReadonlyTitlePost::body));
    let assigned = assign(written, "changed via assign_attributes");
    check("L775", &assigned.attribute(ReadonlyTitlePost::title));
    check("L776", &assigned.attribute(ReadonlyTitlePost::body));
    let draft = assign(assigned, "changed via []=");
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

/// `Model.readonly_attributes`.
fn readonly_columns() -> Vec<&'static str> {
    <ReadonlyTitlePost as Model>::COLUMNS
        .iter()
        .filter(|column| column.readonly)
        .map(|column| column.name)
        .collect()
}

/// `ReadonlyTitlePost.create(title: "cannot change this", body: "changeable")`, checked, then read
/// back and checked again.
async fn readonly_title_post(tx: &Transaction<'_>, keys: [&str; 4]) -> ReadonlyTitlePost {
    let post = ReadonlyTitlePost::new()
        .set(ReadonlyTitlePost::title, "cannot change this")
        .set(ReadonlyTitlePost::body, "changeable")
        .create()
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check(keys[0], &post.title);
    check(keys[1], &post.body);
    let post = ReadonlyTitlePost::find(post.id)
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    check(keys[2], &post.title);
    check(keys[3], &post.body);
    post
}

/// The changeset has no setter for a readonly column: `ui/misc_base__test_readonly_attributes*.rs`.
const NO_TITLE_SETTER: &str = "a write of the readonly column does not compile (see the ui probe)";

#[tokio::test]
async fn base__test_readonly_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L707", &readonly_columns());
    let post = readonly_title_post(&tx, ["L710", "L711", "L714", "L715"]).await;
    let refused = |key: &str| unchecked(key, &["assert_raises"], NO_TITLE_SETTER);
    let mut change = post.change();
    for (raises, title, body, value) in [
        ("L717", "L721", "L722", "changed via assignment"),
        ("L724", "L728", "L729", "changed via write_attribute"),
        ("L731", "L734", "L735", "changed via assign_attributes"),
    ] {
        refused(raises);
        change = change.set(ReadonlyTitlePost::body, value);
        check(title, &change.attribute(ReadonlyTitlePost::title));
        check(body, &change.attribute(ReadonlyTitlePost::body));
    }
    // `update(title:, body:)` raises before it assigns the body.
    refused("L737");
    check("L740", &change.attribute(ReadonlyTitlePost::title));
    check("L741", &change.attribute(ReadonlyTitlePost::body));
    refused("L743");
    let change = change.set(ReadonlyTitlePost::body, "changed via []=");
    check("L747", &change.attribute(ReadonlyTitlePost::title));
    check("L748", &change.attribute(ReadonlyTitlePost::body));
    let saved = change
        .update()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let found = ReadonlyTitlePost::find(saved.id).on(&tx).await;
    check("L753", &pick(&found, |p| p.title.clone()));
    check("L754", &found.map(|p| p.body));
}

/// `raise_on_assign_to_attr_readonly = false`: Rails takes a new title and drops it. Here there is no way to give one, so
/// that it is dropped is the known gap: only the body changes.
#[tokio::test]
async fn base__test_readonly_attributes_when_configured_to_not_raise() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L799", &readonly_columns());
    let mut post = readonly_title_post(&tx, ["L802", "L803", "L806", "L807"]).await;
    for (title, body, value) in [
        ("L813", "L814", "changed via assignment"),
        ("L820", "L821", "changed via write_attribute"),
        ("L826", "L827", "changed via assign_attributes"),
        ("L831", "L832", "changed via update"),
        ("L838", "L839", "changed via []="),
    ] {
        let saved = post
            .change()
            .set(ReadonlyTitlePost::body, value)
            .update()
            .on(&tx)
            .await
            .unwrap_or_else(|e| panic!("update: {e}"));
        post = saved
            .reload()
            .on(&tx)
            .await
            .unwrap_or_else(|e| panic!("reload: {e}"));
        unchecked(title, &["assert_equal"], NO_TITLE_SETTER);
        check(body, &post.body);
    }
    let _ = known_gap(OracleDialect::current(), "readonly-write-ignored");
}

/// `ReadonlyTitlePostWithAbstractParent < ReadonlyTitleAbstractPost`, whose `attr_readonly :title` it inherits. A model
/// has no parent and marks the column itself, so the inheritance is the known gap (D6313).
#[tokio::test]
async fn base__test_readonly_attributes_in_abstract_class_descendant() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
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
        .unsaved(&tx)
        .await;
    check("L793", &built);
    let _ = inheritance_gap();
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
        .update_columns()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("update: {e}"));
    let weird = weird
        .reload()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("reload: {e}"));
    check("L897", &weird.a_b);
    check("L898", &weird.change().attribute(BmWeird::a_b));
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
    // `toggle!(:approved)`
    topic
        .toggle_now(Topic::approved)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("toggle: {e}"));
    let topic = first_topic(&tx).await;
    check("L1271", &approved(&topic));
    // `toggle(:approved)` sets the opposite value and writes nothing.
    let toggled = topic.toggle(Topic::approved);
    check("L1274", &(toggled.attribute(Topic::approved) != Some(true)));
    let reloaded = topic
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
        .last()
        .on(&tx)
        .await;
    check("L1440", &last);
}

#[tokio::test]
async fn base__test_assert_queries_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `execute "select count(*) from developers"`.
    let (_, twice) = Box::pin(capture(async {
        let _a = BmDeveloper::query().count().on(&tx).await;
        BmDeveloper::query().count().on(&tx).await
    }))
    .await;
    check("L1461", &twice.statements.len());
    let (_, once) = capture(BmDeveloper::query().count().on(&tx)).await;
    check("L1462", &once.statements.len());
    let ((), none) = capture(async {}).await;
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
        .select(loco_orm::sql::raw_expr::<i32>("10 as tenderlove"))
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
        .from_table("developers")
        .joins(BmDeveloper::shared_computers)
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
    let parent = reply.related(t3::Reply::topic).first().on(&tx).await;
    let parent = parent.unwrap().expect("a topic");
    check("L581", &first);
    check("L581/0:assert", &(first == parent));
}

/// `DeveloperName < ActiveRecord::Type::String`: only `deserialize` is overridden, so a value is
/// written as it is and read back with the prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// `AttributedDeveloper`: `attribute :name, DeveloperName.new` with `ignored_columns += ["name"]`. The attribute is
/// `#[transient]`: it has the type, and no statement of the model names the column.
#[model(table_name = "developers", ignored_columns = ["name"])]
pub struct AttributedDeveloper {
    pub id: Id<AttributedDeveloper>,
    #[transient]
    pub name: Option<Coded<DeveloperName>>,
}

#[tokio::test]
async fn base__test_when_ignored_attribute_is_loaded_cast_type_should_be_preferred_over_db_type() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = AttributedDeveloper::new().create().on(&tx).await.unwrap();
    // `update_column :name, "name"`: the model has no such column to write, so its row is written through `BmDeveloper`.
    let row = BmDeveloper::find(Id::new(*developer.id.get()))
        .on(&tx)
        .await
        .unwrap();
    let row = row.change().set(BmDeveloper::name, "name");
    row.update_columns().on(&tx).await.unwrap();
    // `where(id: ..).select("*").first`: the ignored column is asked for by hand, and read as the attribute.
    let loaded = AttributedDeveloper::filter(AttributedDeveloper::id.eq(developer.id))
        .select_partial(raw_expr::<Coded<DeveloperName>>("name").read_as(AttributedDeveloper::name))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let name = loaded.read(AttributedDeveloper::name).unwrap();
    check("L1882", &name.0 .0);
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
        &!developer.change().will_save_change_to(BmDeveloper::name),
    );
    check(
        "L1080",
        &!developer.change().will_save_change_to(BmDeveloper::salary),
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
        &developer.change().will_save_change_to(BmDeveloper::name),
    );
    check(
        "L1090",
        &!developer.change().will_save_change_to(BmDeveloper::salary),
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
    // A single-table subclass reads its parent's table name (`SubPinNumber < PinNumber`,
    // `Brand < Category`), which its model spells out.
    unchecked("L430", &["assert_equal"], PARENTS_TABLE);
    unchecked("L431", &["assert_equal"], PARENTS_TABLE);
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
    let copy = Topic::new_from(&topic);
    let held = copy.clone().unsaved(&tx).await;
    check_held("L971", &["assert_nothing_raised"], held.is_ok());
    check("L972", &copy.attribute(Topic::title));
    // Not persisted: the copy has no key.
    check(
        "L973",
        &!held.is_ok_and(|new| new.primary_key_values_present()),
    );
    // Attributes are independent of the original.
    topic.title = Some("a".into());
    let copy = copy.set(Topic::title, "b");
    check("L978", &topic.title);
    check("L979", &copy.attribute(Topic::title));
    // `duped_topic.title.replace "c"`: the copy's own string is changed in place.
    let mut copy = Topic::new_from(&topic)
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("dup: {e}"));
    copy.change_in_place(Topic::title, |title| title.replace_range(.., "c"));
    check("L984", &topic.title);
    check("L987", &copy.get(Topic::author_email_address));
    let stored = copy
        .into_build()
        .create_saved()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    check("L991", &stored.persisted());
    let reloaded = Topic::find(stored.id).on(&tx).await;
    // `assert_not_equal duped_topic.id, topic.id` records the original id.
    check(
        "L992",
        &(stored.id != topic.id).then(|| topic.id.into_inner()),
    );
    check("L995", &reloaded.map(|t| t.title));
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
    let mut sorted = vec![loco_orm::ByKey(two), loco_orm::ByKey(one)];
    sorted.sort();
    let sorted: Vec<Topic> = sorted.into_iter().map(|topic| topic.0).collect();
    check("L667", &sorted);
}

/// A dup is a fresh draft: it carries no associations, so the copy has no posts (D205).
#[tokio::test]
async fn base__test_dup_does_not_copy_associations() {
    use loco_orm_conformance::ar::assoc::f1::{Author, Post};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let posts = author
        .related(Author::posts)
        .order(Post::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap_or_default();
    check("L1035", &relation("Post", &posts));
    // The dup is not saved: what it has is what `posts` of an unsaved record answers.
    let dup = loco_orm::Graph::create(Author::new_from(&author));
    let of_dup = dup
        .load_target(Author::posts)
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("posts: {e}"));
    let none = if of_dup.is_empty() { vec![] } else { posts };
    check("L1038", &relation("Post", &none));
}

/// `Company.find(3).clone`: the row found through the parent is a `Client`, and so is its copy.
#[tokio::test]
async fn base__test_clone_preserves_subtype() {
    use loco_orm_conformance::ar::assoc::t2::AnyCompany;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = AnyCompany::find(Id::new(3))
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"));
    let copy = company.clone();
    // `clone = Company.find(3).clone` is what the block answers.
    let client = match &copy {
        AnyCompany::Client(client) => {
            let mut shown = client.ser();
            // The attribute no column backs.
            shown["attributes"]["metadata"] = Value::Null;
            Some(shown)
        }
        _ => None,
    };
    check("L1043", &client);
    check("L1044", &copy);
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

/// `Company.has_attribute?` / `company.has_attribute?` (`base_test.rb:1604)`: a column, the
/// `alias_attribute :new_name, :name` alias and the virtual `metadata`; `lastname` and `age`
/// are none of them. The class reads the model's attribute list, a new record what it holds.
#[tokio::test]
async fn base__test_has_attribute() {
    use loco_orm_conformance::ar::be::BeAttrCompany as C;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let has = |n: &str| C::has_attribute(n);
    check("L1605", &has("id"));
    check("L1606", &has("type"));
    check("L1607", &has("name"));
    check("L1608", &has("new_name"));
    check("L1609", &has("metadata"));
    check("L1610", &has("lastname"));
    check("L1611", &has("age"));
    let company = C::new().unsaved(&tx).await.unwrap();
    let has = |n: &str| company.has_attribute(n);
    check("L1614", &has("id"));
    check("L1615", &has("type"));
    check("L1616", &has("name"));
    check("L1617", &has("new_name"));
    check("L1618", &has("metadata"));
    check("L1619", &has("lastname"));
    check("L1620", &has("age"));
}

/// `has_attribute?` with a symbol (`base_test.rb:1623)`: a typed name is one spelling, so the
/// answers are the string form's.
#[tokio::test]
async fn base__test_has_attribute_with_symbol() {
    use loco_orm_conformance::ar::be::BeAttrCompany as C;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let has = |n: &str| C::has_attribute(n);
    check("L1624", &has("id"));
    check("L1625", &has("type"));
    check("L1626", &has("name"));
    check("L1627", &has("new_name"));
    check("L1628", &has("metadata"));
    check("L1629", &has("lastname"));
    check("L1630", &has("age"));
    let company = C::new().unsaved(&tx).await.unwrap();
    let has = |n: &str| company.has_attribute(n);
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
    use std::any::TypeId;
    /// The type the model declares for an attribute.
    fn declared<C: loco_orm::Column>(_: C) -> TypeId {
        TypeId::of::<C::Type>()
    }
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
    // The type loco-orm answers for the column, as the Rust type of its values and as Rails' class.
    let (value, class) = match column.rails_type().as_str() {
        "string" => (
            TypeId::of::<String>(),
            "ActiveModel::Type::String".to_owned(),
        ),
        other => (TypeId::of::<()>(), other.to_owned()),
    };
    let custom = declared(AttributedDeveloper::name);
    let is_custom = custom == TypeId::of::<Coded<DeveloperName>>();
    check_held("L14", &["refute_equal"], is_custom && value != custom);
    check("L15", &serde_json::json!({ "__class": class }));
}

// ---- attr_readonly on a foreign key -------------------------------------------------------------

/// `ReadonlyAuthorPost < Post`: `belongs_to :author`, `attr_readonly :author_id`.
#[model(table_name = "posts")]
#[belongs_to(author: Author, foreign_key = author_id)]
pub struct ReadonlyAuthorPost {
    pub id: Id<ReadonlyAuthorPost>,
    #[column(readonly)]
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub body: String,
}

/// The changeset has no setter for the readonly key (`readonly` columns take none), but the writer of
/// the association writes it without an error.
#[tokio::test]
async fn base__test_readonly_attributes_on_belongs_to_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let readonly: Vec<&str> = ReadonlyAuthorPost::COLUMNS
        .iter()
        .filter(|c| c.readonly)
        .map(|c| c.name)
        .collect();
    check("L843", &readonly);
    let author = |name: &'static str| Author::new().set(Author::name, name).create().on(&tx);
    let author1 = author("Alex").await.unwrap();
    let author2 = author("Not Alex").await.unwrap();
    let post = || {
        ReadonlyAuthorPost::new()
            .set(ReadonlyAuthorPost::author_id, author1.id)
            .set(ReadonlyAuthorPost::title, "Hi")
            .set(ReadonlyAuthorPost::body, "there")
            .create()
            .on(&tx)
    };
    for (reload, author_key, raises_key) in [(true, "L851", "L855"), (false, "L861", "L864")] {
        let mut updated = post().await.unwrap();
        if reload {
            updated = updated.reload().on(&tx).await.unwrap();
        }
        let updated = updated
            .change()
            .set(ReadonlyAuthorPost::title, "Hello")
            .set(ReadonlyAuthorPost::body, "world")
            .update()
            .on(&tx)
            .await
            .unwrap();
        let author = updated.related(ReadonlyAuthorPost::author).first();
        check(author_key, &author.on(&tx).await.unwrap());

        let mut refused = post().await.unwrap();
        if reload {
            refused = refused.reload().on(&tx).await.unwrap();
        }
        let set = refused
            .assoc(ReadonlyAuthorPost::author)
            .set(&author2)
            .on(&tx)
            .await;
        let stored = refused.reload().on(&tx).await.unwrap();
        check_held(
            raises_key,
            &["assert_raises"],
            set.is_err() && stored.author_id == Some(author1.id),
        );
    }
}

/// `ActiveRecord::Base.table_name`: the root names no table.
#[tokio::test]
async fn base__test_table_name_for_base_class() {
    let _cx = Cx::new(&[]).await;
    check("L523", &loco_orm::exec::Base::ROOT.table_name());
}

/// `AbstractCompany.table_name`: nor does an abstract class.
#[tokio::test]
async fn base__test_abstract_class_table_name() {
    let _cx = Cx::new(&[]).await;
    check(
        "L1444",
        &loco_orm::exec::Base("AbstractCompany").table_name(),
    );
}

// ---- a record written out and read again (Ruby's `Marshal`, here Rails' own message format) -----

async fn welcome(tx: &Transaction<'_>) -> ar::assoc::Post {
    ar::assoc::Post::find(Id::new(loco_orm_conformance::fixtures::posts::WELCOME))
        .on(tx)
        .await
        .unwrap_or_else(|e| panic!("find: {e}"))
}

fn message_pack_round_trip(post: &ar::assoc::Post) -> Value {
    let bytes = MessagePackRecord::dump(post).unwrap_or_else(|e| panic!("dump: {e}"));
    let back =
        MessagePackRecord::load::<ar::assoc::Post>(&bytes).unwrap_or_else(|e| panic!("load: {e}"));
    record(&back)["attributes"].take()
}

#[tokio::test]
async fn base__test_marshal_round_trip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1511", &message_pack_round_trip(&welcome(&tx).await));
}

#[tokio::test]
async fn base__test_marshal_inspected_round_trip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = welcome(&tx).await;
    let inspected = post.inspect().contains("Welcome to the weblog");
    check("L1521", &inspected.then(|| message_pack_round_trip(&post)));
}

/// The message says that the record is new, and is read back as one: `load_unsaved` refuses a stored record's.
#[tokio::test]
async fn base__test_marshal_new_record_round_trip() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = ar::assoc::Post::new()
        .unsaved(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let bytes = MessagePackRecord::dump_unsaved(&post).unwrap_or_else(|e| panic!("dump: {e}"));
    let back = MessagePackRecord::load_unsaved::<ar::assoc::Post>(&bytes);
    let stored = MessagePackRecord::load::<ar::assoc::Post>(&bytes);
    check_held(
        "L1528",
        &["assert_predicate"],
        back.is_ok_and(|back| back.inspect() == post.inspect()) && stored.is_err(),
    );
}

// ---- the database of a task (Rails' `connection_handler` of a thread) ------------------------------

/// The database statements of this task run on; its identity stands for the handler.
fn current_pool() -> Option<u64> {
    loco_orm::Current::db().map(|db| db.pool_id(loco_orm::Role::Writing))
}

/// A database of its own for the other task (`ConnectionHandler.new`).
async fn other_database() -> loco_orm::Db {
    loco_orm::Db::connect("sqlite::memory:")
        .await
        .unwrap_or_else(|e| panic!("connect: {e}"))
}

/// The handler a thread sets is that thread's; the caller keeps its own.
#[tokio::test]
async fn base__test_connection_handler_can_be_overridden() {
    let cx = Cx::new(&[]).await;
    let (original, other) = (cx.db().clone(), other_database().await);
    let ids = [&original, &other].map(|db| Some(db.pool_id(loco_orm::Role::Writing)));
    let (before, thread, after) = original
        .scope(async {
            let before = current_pool();
            let task = tokio::spawn(async move { other.scope(async { current_pool() }).await });
            (before, task.await.unwrap(), current_pool())
        })
        .await;
    check_held(
        "L1731",
        &["assert_equal"],
        before == ids[0] && after == before && ids[0] != ids[1],
    );
    check_held("L1732", &["assert_equal"], thread == ids[1]);
}

/// A change in the main thread while the other thread is inside its own handler does not reach that thread.
#[tokio::test]
async fn base__test_changing_a_connection_handler_in_a_main_thread_does_not_poison_the_other_threads(
) {
    let cx = Cx::new(&[]).await;
    let (original, other) = (cx.db().clone(), other_database().await);
    let ids = [&original, &other].map(|db| Some(db.pool_id(loco_orm::Role::Writing)));
    let (latch1, entered) = tokio::sync::oneshot::channel::<()>();
    let (latch2, changed) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(async move {
        other
            .scope(async {
                latch1.send(()).unwrap();
                changed.await.unwrap();
                current_pool()
            })
            .await
    });
    entered.await.unwrap();
    let (main, thread) = original
        .scope(async {
            latch2.send(()).unwrap();
            let thread = task.await.unwrap();
            (current_pool(), thread)
        })
        .await;
    check_held("L1771", &["assert_equal"], thread == ids[1]);
    check_held(
        "L1772",
        &["assert_equal"],
        main == ids[0] && ids[0] != ids[1],
    );
}

/// `ThirdAbstractClass.connected_to(role: :reading)`: the class never connected, so a scope on it is refused.
#[tokio::test]
async fn base__test_cannot_call_connected_to_on_the_abstract_class_that_did_not_establish_the_connection(
) {
    use loco_orm::{Base, Registry, Role, Scope, ShardKey};
    const SECOND: Base = Base("SecondAbstractClass");
    const THIRD: Base = Base("ThirdAbstractClass");
    let cx = Cx::new(&[]).await;
    let reg = Registry::new()
        .connect(Base::ROOT, ShardKey::DEFAULT, cx.db().clone())
        .connect(SECOND, ShardKey::DEFAULT, cx.db().clone());
    let reading = |base| reg.route(base, &Scope::new().on(&[base]).role(Role::Reading));
    let refused = match reading(THIRD) {
        Err(loco_orm::Error::Configuration(message)) => Some(message),
        _ => None,
    };
    check_held(
        "L1970",
        &["assert_raises"],
        refused.is_some() && reading(SECOND).is_ok(),
    );
    check("L1974", &refused);
}

/// `connected_to_many([ActiveRecord::Base], ..)` is refused in Rails: `Base` is every class, not one of many.
#[tokio::test]
async fn base__test_connected_to_many_cannot_be_called_with_classes_that_include_activerecord_base()
{
    use loco_orm::{Base, Registry, Role, Scope, ShardKey};
    let cx = Cx::new(&[]).await;
    let reg = Registry::new().connect(Base::ROOT, ShardKey::DEFAULT, cx.db().clone());
    let scope = Scope::new().on(&[Base::ROOT]).role(Role::Writing);
    let Err(loco_orm::Error::Configuration(message)) = reg.route(Base::ROOT, &scope) else {
        panic!("the scope was not refused");
    };
    loco_orm_conformance::oracle::check_sentence("L2010", &message);
}
