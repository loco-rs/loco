//! `associations/has_many_associations_test.rb`: the rows of unit HM (D201).
//!
//! `has_many :all_bulbs, -> { unscope(where: :name) }` is a relation `scope` whose `unscope`
//! acts on the default scope under it (D201); `includes` is `.includes(..)` (D61); `post.comments`
//! is `post.related(..)`. A relation read whose statement Rails writes with the scope before
//! the owner key (`WHERE bulbs.name = ? AND bulbs.car_id = ?`) is checked by value (D195 note
//! on term order).
use crate::common::relation;
use loco_orm::has_inverse;
use loco_orm::sql::sum;
use loco_orm::validate::{Valid, ValidationContext};
use loco_orm_conformance::ar::ab::CountedTaggedPost;
use loco_orm_conformance::ar::assoc::cw::{CwBulb, CwCar};
use loco_orm_conformance::ar::assoc::f1::{Post as F1Post, Reader as F1Reader};
use loco_orm_conformance::ar::assoc::h3::{HMinivan, HSpeedometer};
use loco_orm_conformance::ar::assoc::hb::{ExtPost, NamedExtension};
use loco_orm_conformance::ar::assoc::mg::{MgDeveloper, MgFirm};
use loco_orm_conformance::ar::assoc::nq::NqPost;
use loco_orm_conformance::ar::assoc::q3::Relation;
use loco_orm_conformance::ar::assoc::sd::{SdCollege, SdStudent};
use loco_orm_conformance::ar::assoc::AsRails;
use loco_orm_conformance::ar::au::{
    count_of, take_log, AuCallbackBulb, AuCar, AuContract, AuFirm, AuRaiseClient, AuRaiseFirm,
    AuTire,
};
use loco_orm_conformance::ar::cr::{CrAuthor, CrBook, CrChapter, ShBlogPost, ShComment};
use loco_orm_conformance::ar::eg::{EgClient, EgFirm};
use loco_orm_conformance::ar::hm::*;
use loco_orm_conformance::ar::ms::{MsAuthor, MsClient, MsComment, MsFirm, MsPost};
use loco_orm_conformance::ar::rr::{ReadonlyP, RrAuthor};
use loco_orm_conformance::ar::sc::{PlainPost, PostCategorization, ScAuthor};
use loco_orm_conformance::ar::vi::{
    ViFamousPirate, ViFamousPirateContext, ViFamousShip, ViFamousShipContext,
};
use loco_orm_conformance::oracle::check_relation_sql;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::c::Comment as SComment;
use loco_orm_conformance::schema::e::Essay;
use loco_orm_conformance::sql::Sql;
use std::sync::atomic::Ordering;

/// The fixtures of `HasManyAssociationsTest` (`has_many_associations_test.rb:121`) that have a
/// fixture file here, and `essays` (loaded by an earlier test class in the Rails run).
const FIXTURES: &[&str] = &[
    "accounts",
    "categories",
    "companies",
    "developers",
    "projects",
    "developers_projects",
    "topics",
    "authors",
    "author_addresses",
    "comments",
    "posts",
    "readers",
    "taggings",
    "cars",
    "tags",
    "categorizations",
    "zines",
    "interests",
    "humans",
    "essays",
    "people",
];

/// `Car.create!` and its two bulbs `Bulb.create! name: "defaulty", car: car` / `name: other`.
///
/// The harness resets every integer key's sequence per test (`RESET_SEQUENCES`), `"ID"` of
/// `bulbs` included. Rails' recorder did not reset it, and the recorded keys of one test are
/// stable (`ID: 18`, not volatile), so that test seeds the sequence where the recorder had it.
async fn car_with_bulbs(tx: &Transaction<'_>, other: &str) -> (HmCar, HmBulb, HmBulb) {
    car_with_bulbs_from(tx, other, None).await
}

async fn car_with_bulbs_from(
    tx: &Transaction<'_>,
    other: &str,
    pg_first: Option<i64>,
) -> (HmCar, HmBulb, HmBulb) {
    let on_postgres = loco_orm_conformance::oracle::Dialect::current()
        == loco_orm_conformance::oracle::Dialect::Postgres;
    if let (Some(first), true) = (pg_first, on_postgres) {
        loco_orm::raw::execute(&format!(
            "SELECT setval(pg_get_serial_sequence('bulbs', 'ID'), {first}, false)"
        ))
        .run()
        .on(tx)
        .await
        .unwrap();
    }
    let car = HmCar::new().create().on(tx).await.unwrap();
    let bulb1 = HmBulb::new()
        .set(HmBulb::car_id, car.id)
        .set(HmBulb::name, "defaulty")
        .create()
        .on(tx)
        .await
        .unwrap();
    let bulb2 = HmBulb::new()
        .set(HmBulb::car_id, car.id)
        .set(HmBulb::name, other)
        .create()
        .on(tx)
        .await
        .unwrap();
    (car, bulb1, bulb2)
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_custom_primary_key() {
    // `Author#essays` is `has_many :essays, primary_key: :name, as: :writer`: `essays.writer_id`
    // is the author's name, and the `writer_type` test is the relation's own filter.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let essays = Essay::query()
        .filter(Essay::writer_id.eq("David"))
        .all()
        .on(&tx)
        .await;
    check("L88#0", &relation("Essay", &essays));
    let david = HmAuthor::query()
        .filter(HmAuthor::name.eq("David"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let essays = david
        .related(HmAuthor::essays)
        .order(Essay::id)
        .all()
        .on(&tx)
        .await;
    check("L88#0", &relation("Essay", &essays));
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_ignores_include_option() {
    // `readers_with_person_ids` of `has_many :readers_with_person, -> { includes(:person) }`:
    // the include is a `.includes(..)`, which the id read never carries.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = F1Post::query()
        .filter(F1Post::title.eq("Welcome to the weblog"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let ids = welcome
        .related(F1Post::readers)
        .includes(F1Reader::person)
        .order(F1Reader::id)
        .ids()
        .on(&tx)
        .await
        .map(|ids| ids.iter().map(|id| *id.get()).collect::<Vec<_>>());
    check("L2184", &ids);
}

#[tokio::test]
async fn associations__has_many_associations__test_does_not_duplicate_associations_when_used_with_natural_primary_keys(
) {
    let cx = Cx::new(&["speedometers", "minivans"]).await;
    let tx = cx.tx().await;
    let speedometer = HSpeedometer::new()
        .set(HSpeedometer::speedometer_id, "4")
        .create()
        .on(&tx)
        .await
        .unwrap();
    speedometer
        .related(HSpeedometer::minivans)
        .create(
            HMinivan::new()
                .set(HMinivan::minivan_id, "a-van-red")
                .set(HMinivan::name, "a van")
                .set(HMinivan::color, "red"),
        )
        .on(&tx)
        .await
        .unwrap();
    let vans = speedometer
        .related(HSpeedometer::minivans)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2841", &vans.len());
    let again = HSpeedometer::find("4".to_owned()).on(&tx).await.unwrap();
    let vans = again
        .related(HSpeedometer::minivans)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2842", &vans.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_can_unscope_the_default_scope_of_the_associated_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (car, _bulb1, _bulb2) = car_with_bulbs_from(&tx, "other", Some(18)).await;
    let bulbs = car
        .related(HmCar::bulbs)
        .order(HmBulb::id)
        .all()
        .on(&tx)
        .await;
    check("L2850", &relation("Bulb", &bulbs));
    let all = car
        .related(HmCar::all_bulbs)
        .order(HmBulb::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2851", &all);
    let included = HmCar::query()
        .includes(HmCar::all_bulbs)
        .filter(HmCar::id.eq(car.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L2852", &sorted(included.all_bulbs()));
    let eager = HmCar::query()
        .eager_load(HmCar::all_bulbs)
        .filter(HmCar::id.eq(car.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L2853", &sorted(eager.all_bulbs()));
}

#[tokio::test]
async fn associations__has_many_associations__test_can_unscope_and_where_the_default_scope_of_the_associated_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (car, _bulb1, _bulb2) = car_with_bulbs(&tx, "other").await;
    let bulbs = car
        .related(HmCar::bulbs)
        .order(HmBulb::id)
        .all()
        .on(&tx)
        .await;
    check("L2861", &relation("Bulb", &bulbs));
    let other = car
        .related(HmCar::other_bulbs)
        .order(HmBulb::id)
        .all()
        .on(&tx)
        .await;
    check("L2862", &relation("Bulb", &other));
}

#[tokio::test]
async fn associations__has_many_associations__test_can_rewhere_the_default_scope_of_the_associated_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (car, _bulb1, _bulb2) = car_with_bulbs(&tx, "old").await;
    let bulbs = car
        .related(HmCar::bulbs)
        .order(HmBulb::id)
        .all()
        .on(&tx)
        .await;
    check("L2870", &relation("Bulb", &bulbs));
    let old = car
        .related(HmCar::old_bulbs)
        .order(HmBulb::id)
        .all()
        .on(&tx)
        .await;
    check("L2871", &relation("Bulb", &old));
}

#[tokio::test]
async fn associations__has_many_associations__test_unscopes_the_default_scope_of_associated_model_when_used_with_include(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (car, _bulb1, _bulb2) = car_with_bulbs(&tx, "other").await;
    let included = HmCar::query()
        .includes(HmCar::all_bulbs2)
        .filter(HmCar::id.eq(car.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L2879", &sorted(included.all_bulbs2()));
    let eager = HmCar::query()
        .eager_load(HmCar::all_bulbs2)
        .filter(HmCar::id.eq(car.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L2880", &sorted(eager.all_bulbs2()));
}

/// `.sort_by(&:id)`.
fn sorted(bulbs: &[HmBulb]) -> Vec<HmBulb> {
    let mut bulbs = bulbs.to_vec();
    bulbs.sort_by_key(|b| *b.id.get());
    bulbs
}

/// `post.reload.comments_count` (the counter column `legacy_comments_count`).
async fn counted(tx: &Transaction<'_>, id: Id<HmPost>) -> i32 {
    HmPost::find(id)
        .on(tx)
        .await
        .unwrap()
        .legacy_comments_count
        .unwrap()
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_update_changing_ids_of_inversed_association_changes_the_counter_cache(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1522", &has_inverse(HmPost::comments));
    let posts = HmPost::query()
        .order(HmPost::id)
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (post1, post2) = (&posts[0], &posts[1]);
    let count1 = post1.related(HmPost::comments).count().on(&tx).await;
    let count1 = count1.unwrap();
    let count2 = post2.related(HmPost::comments).count().on(&tx).await;
    let count2 = count2.unwrap();
    for (key, expected) in [
        ("L1531#0", count1 - 1),
        ("L1532#0", count2 + 1),
        ("L1535#0", count1),
        ("L1536#0", count2),
    ] {
        check(key, &expected);
    }

    let first = post1
        .related(HmPost::comments)
        .order(HmComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    first
        .change()
        .set(HmComment::post_id, post2.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L1531#0", &counted(&tx, post1.id).await);
    check("L1532#0", &counted(&tx, post2.id).await);

    let back = post2
        .related(HmPost::comments)
        .order(HmComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    back.change()
        .set(HmComment::post_id, post1.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L1535#0", &counted(&tx, post1.id).await);
    check("L1536#0", &counted(&tx, post2.id).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_three_levels_of_dependence() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic#author_email_address` defaults to `test@test.com` (`topic.rb`).
    let new = |title: &str| {
        HmTopic::new()
            .set(HmTopic::title, title)
            .set(HmTopic::author_email_address, TOPIC_EMAIL)
            .set(HmTopic::written_on, topic_written_on())
    };
    let topic = new("neat and simple").create().on(&tx).await.unwrap();
    let reply = topic
        .assoc(HmTopic::replies)
        .create(
            new("neat and simple")
                .set(HmTopic::content, "still digging it")
                .set(HmTopic::type_, "Reply"),
        )
        .on(&tx)
        .await
        .unwrap();
    reply
        .assoc(HmTopic::replies)
        .create(
            new("neat and simple")
                .set(HmTopic::content, "ain't complaining")
                .set(HmTopic::type_, "Reply"),
        )
        .on(&tx)
        .await
        .unwrap();
    // `topic.destroy` of the record in hand; its value, the topic, is not what the test asks for.
    let destroyed = topic.destroy().on(&tx).await;
    loco_orm_conformance::oracle::check_holds("L1934", destroyed.is_ok());
}

#[tokio::test]
async fn associations__has_many_associations__test_dependence_with_transaction_support_on_failure()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = HmFirm::query()
        .filter(HmFirm::type_.eq("Firm"))
        .order(HmFirm::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let clients = firm.related(HmFirm::clients).all().on(&tx).await.unwrap();
    check("L1940", &clients.len());
    // `clients.last.instance_eval { def overwrite_to_raise() raise "Trigger rollback" end }`
    RAISING_CLIENT.store(*clients.last().unwrap().id.get(), Ordering::SeqCst);
    // `firm.destroy rescue "do nothing"`: the destroy of the last client raises, and the
    // deletes of the first two go back with the owner's.
    let destroyed = firm.clone().destroy().on(&tx).await;
    RAISING_CLIENT.store(0, Ordering::SeqCst);
    let failure = destroyed.unwrap_err();
    if !matches!(
        failure,
        Error::Aborted {
            operation: Op::Delete,
            ..
        } | Error::NotDestroyed { .. }
    ) {
        panic!("the destroy of the raising client ended with {failure:?}, not an aborted delete");
    }
    let left = HmClient::query()
        .filter(HmClient::firm_id.eq(firm.id))
        .filter(HmClient::type_.eq("Client"))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1945", &left.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_default_select() {
    // `posts(:welcome).comments.first.attributes.keys.sort`: a record read through the
    // relation carries every column of the table.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = HmWelcomePost::query()
        .filter(HmWelcomePost::title.eq("Welcome to the weblog"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let first = welcome
        .related(HmWelcomePost::comments)
        .order(SComment::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut keys: Vec<String> = loco_orm_conformance::ser::record(&first)["attributes"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    keys.sort();
    check("L1002", &keys);
}

#[tokio::test]
async fn associations__has_many_associations__test_find_all_with_include_and_conditions() {
    // `Developer.all.merge!(joins: :audit_logs, where: { "audit_logs.message" => nil, name: "Smith" })`
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = HmDeveloper::query()
        .joins(HmDeveloper::audit_logs)
        .filter(HmAuditLog::message.is_null())
        .filter(HmDeveloper::name.eq("Smith"))
        .all()
        .on(&tx)
        .await;
    check("L972", &found);
}

#[tokio::test]
async fn associations__has_many_associations__test_joining_through_a_polymorphic_association_with_a_where_clause(
) {
    // `Category.joins(:human_writers_of_typed_essays).count` after
    // `TypedEssay.create! category: category, writer: writer`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let writer = HmHuman::query()
        .filter(HmHuman::name.eq("Gordon"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let category = HmCategory::query()
        .filter(HmCategory::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    HmEssay::new()
        .set(HmEssay::type_, "TypedEssay")
        .set(HmEssay::category_id, category.name.clone())
        .set(HmEssay::writer_id, writer.name.clone().unwrap())
        .set(HmEssay::writer_type, "Human")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let joined = HmCategory::query()
        .joins(HmCategory::human_writers_of_typed_essays)
        .count()
        .on(&tx)
        .await;
    check("L2651", &joined);
}

#[tokio::test]
async fn associations__has_many_associations__test_attributes_are_set_when_initialized_from_has_many_null_relationship(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bulb = HmCar::new()
        .set(HmCar::name, "honda")
        .related(HmCar::all_bulbs)
        .filter(HmBulb::name.eq("headlight"))
        .first_or_initialize(HmBulb::new())
        .on(&tx)
        .await
        .unwrap();
    bulb.new_record().then_some(()).expect("an unsaved bulb");
    check("L2687", &bulb.get(HmBulb::name));
}

#[tokio::test]
async fn associations__has_many_associations__test_attributes_are_set_when_initialized_from_polymorphic_has_many_null_relationship(
) {
    use loco_orm_conformance::schema::t::Tag;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let tag = Tag::new()
        .set(Tag::name, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let tag_id = i32::try_from(*tag.id.get()).unwrap();
    let tagging = HmTaggedPost::new()
        .set(HmTaggedPost::title, "title")
        .set(HmTaggedPost::body, "bar")
        .related(HmTaggedPost::taggings)
        .filter(HmTagging::tag_id.eq(tag_id))
        .first_or_initialize(HmTagging::new())
        .on(&tx)
        .await
        .unwrap();
    let OrNew::New(built) = &tagging else {
        panic!("the lookup found a tagging");
    };
    check("L2696", &built.get(HmTagging::tag_id));
    let record = crate::common::new_record(built, &tx).await;
    check("L2697", &record["attributes"]["taggable_type"]);
}

#[tokio::test]
async fn associations__has_many_associations__test_build_with_polymorphic_has_many_does_not_allow_to_override_type_and_id(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = HmTaggedPost::find(1).on(&tx).await.unwrap();
    // `build(taggable_id: 99, taggable_type: "ShouldNotChange")`: the pair is one typed value here,
    // so another type cannot be named; another post can.
    let mut taggings = welcome.assoc(HmTaggedPost::taggings).collection();
    let tagging = taggings
        .build(HmTagging::new().set(
            HmTagging::taggable,
            HmTaggingTaggable::HmTaggedPost(Id::new(99)),
        ))
        .clone()
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored =
        loco_orm_conformance::ser::record(&HmTagging::find(tagging.id).on(&tx).await.unwrap());
    check("L2658", &stored["attributes"]["taggable_id"]);
    check("L2659", &stored["attributes"]["taggable_type"]);
}

// ---- known gaps: each stops on the GAPS-PP.md row its slug names -------------------

#[tokio::test]
async fn associations__has_many_associations__test_build_from_association_should_respect_scope() {
    // Rails L287: a new row built through the association of an unsaved author starts from the
    // link's scope.
    let _cx = Cx::new(&["authors", "posts"]).await;
    let post = ScAuthor::new()
        .related(ScAuthor::thinking_posts)
        .build(PlainPost::new());
    check("L291", &post.get(PlainPost::title));
}

/// What a new `Bulb` starts with by the scope in force while the last built one was initialized.
static SCOPE_IN_HOOK: std::sync::Mutex<Option<Option<String>>> = std::sync::Mutex::new(None);

/// `Car` with `has_many :foo_bulbs, -> { where(name: "foo") }`.
#[model(table_name = "cars")]
#[has_many(foo_bulbs: ScopeBulb, foreign_key = car_id, scope = |q| q.unscope(ScopeBulb::name).filter(ScopeBulb::name.eq("foo")))]
pub struct ScopeCar {
    id: Id<ScopeCar>,
}

/// `Bulb`: `after_initialize :record_scope_after_initialize`.
#[model(table_name = "bulbs", callbacks, default_scope = defaulty)]
pub struct ScopeBulb {
    #[column(name = "ID")]
    id: Id<ScopeBulb>,
    car_id: Option<Id<ScopeCar>>,
    name: Option<String>,
}

fn defaulty(q: Query<ScopeBulb>) -> Query<ScopeBulb> {
    q.filter(ScopeBulb::name.eq("defaulty"))
}

impl Callbacks for ScopeBulb {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_build(|_| {
            *SCOPE_IN_HOOK.lock().unwrap() = Some(Self::query().scope_for_create().get(Self::name));
        });
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_build_and_create_should_not_happen_within_scope()
{
    let cx = Cx::new(&["cars", "bulbs"]).await;
    let tx = cx.tx().await;
    let car = ScopeCar::find(1).on(&tx).await.unwrap();
    let bulbs = car.assoc(ScopeCar::foo_bulbs);
    // `scope_after_initialize` is what `Bulb.all` starts a new row with while the hook runs
    let seen = || {
        let at_init = SCOPE_IN_HOOK.lock().unwrap().take();
        serde_json::json!({ "name": at_init.unwrap() })
    };
    let built = bulbs.build(ScopeBulb::new());
    check("L510", &seen());
    drop(built);
    bulbs.create(ScopeBulb::new()).on(&tx).await.unwrap();
    check("L513", &seen());
    bulbs.create(ScopeBulb::new()).on(&tx).await.unwrap();
    check("L516", &seen());
}

#[tokio::test]
async fn associations__has_many_associations__test_no_sql_should_be_fired_if_association_already_loaded(
) {
    // Rails L519: `Car.create(name: "honda")`, `bulbs = Car.first.bulbs; bulbs.to_a`, then `first` ..
    // `last` on the loaded collection, each under `assert_no_queries`. The readers are the ones
    // that read the database when the collection is not loaded.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    HmCar::new()
        .set(HmCar::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let car = HmCar::query()
        .order(HmCar::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut bulbs = car.assoc(HmCar::bulbs).load().on(&tx).await.unwrap();
    for (key, n) in [
        ("L524/1:assert_equal", 0),
        ("L528/1:assert_equal", 1),
        ("L532/1:assert_equal", 2),
        ("L536/1:assert_equal", 3),
        ("L540/1:assert_equal", 4),
        ("L544/1:assert_equal", 41),
    ] {
        let (entry, sql) = capture(bulbs.nth(n).on(&tx)).await;
        entry.unwrap();
        check(key, &sql.statements.len());
    }
    for (key, from_last) in [("L548/1:assert_equal", 3), ("L552/1:assert_equal", 2)] {
        let (entry, sql) = capture(async {
            let size = bulbs.size().on(&tx).await.unwrap();
            match size.checked_sub(from_last) {
                Some(n) => bulbs.nth(n).on(&tx).await.unwrap(),
                None => None,
            }
        })
        .await;
        drop(entry);
        check(key, &sql.statements.len());
    }
    let (entry, sql) = capture(bulbs.last_entry().on(&tx)).await;
    entry.unwrap();
    check("L556/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_cant_save_has_many_readonly_association() {
    // `authors(:david).readonly_comments`: a `has_many :through` declared `readonly` loads
    // `Readonly<Comment>` rows, which have no write API (`tests/ui/rr_readonly_relation.rs`), so
    // the `save!` raise of L735 is a compile error and `readonly?` of L736 is the row's type.
    let cx = Cx::new(&["authors", "author_addresses", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let david = RrAuthor::query()
        .filter(RrAuthor::id.eq(Id::new(1)))
        .includes(RrAuthor::readonly_comments)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    for (index, comment) in david.readonly_comments().iter().enumerate() {
        check(&format!("L736#{index}"), &comment.readonly_p());
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_find_scoped_grouped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = MsFirm::find(1).on(&tx).await.unwrap();
    // `clients_grouped_by_firm_id`: `group("firm_id").select("firm_id")`. `size` and `length` are the number of groups.
    let by_firm = || {
        firm.related(MsFirm::clients)
            .group(MsClient::firm_id)
            .select(MsClient::firm_id)
    };
    check("L990", &by_firm().size().on(&tx).await.unwrap());
    check("L991", &by_firm().all().on(&tx).await.unwrap().len());
    let by_name = || {
        firm.related(MsFirm::clients)
            .group(MsClient::name)
            .select(MsClient::name)
    };
    check("L992", &by_name().size().on(&tx).await.unwrap());
    check("L993", &by_name().all().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_many_associations__test_find_scoped_grouped_having() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `popular_grouped_posts`: `group("type").having("SUM(legacy_comments_count) > 1").select("type")`.
    let popular = |author: MsAuthor| {
        author
            .related(MsAuthor::posts)
            .group(MsPost::type_)
            .having(sum(MsPost::legacy_comments_count).gt(1_i64))
            .select(MsPost::type_)
    };
    let david = MsAuthor::find(1).on(&tx).await.unwrap();
    check("L997", &popular(david).all().on(&tx).await.unwrap().len());
    let mary = MsAuthor::find(2).on(&tx).await.unwrap();
    check("L998", &popular(mary).all().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_many_associations__test_select_query_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = MsPost::find(1).on(&tx).await.unwrap();
    // `posts(:welcome).comments.select(:id, :body).first.attributes.keys`
    let first = welcome
        .related(MsPost::comments)
        .order(MsComment::id.asc())
        .select_partial((MsComment::id, MsComment::body))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1006", &first.attribute_names());
}

#[tokio::test]
async fn associations__has_many_associations__test_transactions_when_adding_to_persisted() {
    // `clients_of_firm.concat(good, bad)` saves the new records in one transaction; `bad`
    // raises, so `good` is rolled back with it. The unsaved pair goes through a graph save.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = AuRaiseFirm::find(1).on(&tx).await.unwrap();
    let good = AuRaiseClient::new()
        .set(AuRaiseClient::type_, "Client")
        .set(AuRaiseClient::name, "Good");
    let bad = AuRaiseClient::new()
        .set(AuRaiseClient::type_, "Client")
        .set(AuRaiseClient::name, "Bad");
    let saved = Graph::of(&firm)
        .has_many(AuRaiseFirm::clients_of_firm, Graph::create(good))
        .has_many(AuRaiseFirm::clients_of_firm, Graph::create(bad))
        .save()
        .on(&tx)
        .await;
    saved.unwrap_err();
    let rows = firm
        .related(AuRaiseFirm::clients_of_firm)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let rows: Vec<AsRails<'_, AuRaiseClient>> = rows.iter().map(AsRails).collect();
    check("L1106", &relation("Client", &Ok(rows)));
}

#[tokio::test]
async fn associations__has_many_associations__test_transactions_when_replacing_on_persisted() {
    // `clients_of_firm = [good]`, then `= [bad]` where `bad` raises on save: the second
    // replacement is undone as a whole, so the collection still reads `[good]`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = AuRaiseFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(AuRaiseFirm::clients_of_firm);
    let none: [AuRaiseClient; 0] = [];
    clients
        .replace_with(
            &none,
            [AuRaiseClient::new()
                .set(AuRaiseClient::type_, "Client")
                .set(AuRaiseClient::name, "Good")],
        )
        .on(&tx)
        .await
        .unwrap();
    // The harness's transaction is not joinable (Rails' fixture transaction), so `replace` runs in
    // a savepoint of its own and the failed second replacement takes its leavers back.
    let failed = clients
        .replace_with(
            &none,
            [AuRaiseClient::new()
                .set(AuRaiseClient::type_, "Client")
                .set(AuRaiseClient::name, "Bad")],
        )
        .on(&tx)
        .await
        .unwrap_err();
    // `rescue Client::RaisedOnSave`: the error is the one the hook raised.
    matches!(&failed, Error::Configuration(m) if m == "raised on save")
        .then_some(())
        .expect("the hook's own error");
    let rows = firm
        .related(AuRaiseFirm::clients_of_firm)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let rows: Vec<AsRails<'_, AuRaiseClient>> = rows.iter().map(AsRails).collect();
    check("L2133", &relation("Client", &Ok(rows)));
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_models_with_composite_keys() {
    // `Cpk::Author#books` is `has_many :books, dependent: :delete_all` over a model keyed by
    // `(author_id, id)`.
    let cx = Cx::new(&["cpk_authors", "cpk_books"]).await;
    let tx = cx.tx().await;
    let author = CrAuthor::query()
        .filter(CrAuthor::name.eq("Alice"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let books = author
        .related(CrAuthor::books)
        .order(CrBook::author_id)
        .order(CrBook::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1300",
        &author
            .related(CrAuthor::books)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    author
        .assoc(CrAuthor::books)
        .delete(&books[0])
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1305",
        &author
            .related(CrAuthor::books)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_sharded_deleting_models() {
    // Rails L1308: `blog_post.delete_comments.delete(first, second)` over the `(blog_id, blog_post_id)` key.
    const BLOG: i32 = 969_142_904;
    const POST: i64 = 357_271_355;
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let blog_post = ShBlogPost::find((BLOG, POST)).on(&tx).await.unwrap();
    check(
        "L1312",
        &blog_post
            .related(ShBlogPost::delete_comments)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let comments = blog_post
        .related(ShBlogPost::delete_comments)
        .order(ShComment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(
        blog_post
            .assoc(ShBlogPost::delete_comments)
            .delete_many(&comments[..2])
            .on(&tx),
    )
    .await;
    let delete = sql
        .statements
        .iter()
        .find(|s| s.starts_with("DELETE"))
        .unwrap();
    // Rails' pattern, with the redundant parentheses (`redundant-parentheses`) around each key term optional.
    check_match(
        "L1326",
        delete,
        r#"DELETE.*WHERE.* \(\(?"sharded_comments"\."blog_id" = .* AND "sharded_comments"\."id" = .*\)? OR \(?"sharded_comments"\."blog_id" = .* AND "sharded_comments"\."id" = .*\)?\)"#,
    );
    check(
        "L1330",
        &blog_post
            .related(ShBlogPost::delete_comments)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_updates_counter_cache_with_dependent_delete_all(
) {
    // `post.update_columns(taggings_with_delete_all_count: post.tags_count)`, then
    // `assert_difference "post.reload.taggings_with_delete_all_count", -1 { post.taggings_with_delete_all.delete(first) }`:
    // the has_many names its own counter (the child's belongs_to moves `tags_count`, not this
    // column), so the delete moves it by the number of rows taken out.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CountedTaggedPost::find(1).on(&tx).await.unwrap();
    let post = post
        .clone()
        .change()
        .set(
            CountedTaggedPost::taggings_with_delete_all_count,
            post.tags_count,
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    let first = post
        .related(CountedTaggedPost::taggings_with_delete_all)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = CountedTaggedPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .taggings_with_delete_all_count;
    post.assoc(CountedTaggedPost::taggings_with_delete_all)
        .delete(&first)
        .on(&tx)
        .await
        .unwrap();
    let after = CountedTaggedPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .taggings_with_delete_all_count;
    check("L1461", &(after.unwrap_or(0) - before.unwrap_or(0)));
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_updates_counter_cache_with_dependent_destroy(
) {
    // `post.update_columns(taggings_with_destroy_count: post.tags_count)`, then
    // `assert_difference "post.reload.taggings_with_destroy_count", -1 { post.taggings_with_destroy.delete(first) }`:
    // the has_many names its own counter (the child's belongs_to moves `tags_count`, not this
    // column), so the delete moves it by the number of rows taken out.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CountedTaggedPost::find(1).on(&tx).await.unwrap();
    let post = post
        .clone()
        .change()
        .set(
            CountedTaggedPost::taggings_with_destroy_count,
            post.tags_count,
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    let first = post
        .related(CountedTaggedPost::taggings_with_destroy)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = CountedTaggedPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .taggings_with_destroy_count;
    post.assoc(CountedTaggedPost::taggings_with_destroy)
        .delete(&first)
        .on(&tx)
        .await
        .unwrap();
    let after = CountedTaggedPost::find(1)
        .on(&tx)
        .await
        .unwrap()
        .taggings_with_destroy_count;
    check("L1470", &(after.unwrap_or(0) - before.unwrap_or(0)));
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_empty_with_counter_cache() {
    // Rails L1475: `assert_no_queries { assert_not_empty post.comments }` on the unloaded
    // association: with a counter cache, `empty?` is the owner's counter, no statement.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = NqPost::find(1).on(&tx).await.unwrap();
    let (size, sql) = capture(post.assoc(NqPost::comments).size().on(&tx)).await;
    check("L1477/1:assert", &(size.unwrap() > 0));
    check("L1477/5:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_restrict_with_error() {
    use loco_orm_conformance::ar::assoc::ag::AgRestrictedErrorMany as Firm;
    use loco_orm_conformance::ar::assoc::f2::RestrictedChild;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::new()
        .set(Firm::name, "restrict")
        .create()
        .on(&tx)
        .await
        .unwrap();
    firm.assoc(Firm::companies)
        .create(RestrictedChild::new().set(RestrictedChild::name, "child"))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1998/0:assert",
        &firm
            .related(Firm::companies)
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    let destroyed = firm.clone().destroy().on(&tx).await;
    let errors = destroyed
        .as_ref()
        .err()
        .and_then(Error::validation)
        .unwrap();
    check("L2002/0:assert", &!errors.full_messages().is_empty());
    check("L2004", &errors.full_messages().first());
    check(
        "L2005",
        &Firm::query()
            .filter(Firm::name.eq("restrict"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L2006",
        &firm
            .related(Firm::companies)
            .filter(RestrictedChild::name.eq("child"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_restrict_with_error_with_locale() {
    use loco_orm::messages::Messages;
    use loco_orm_conformance::ar::assoc::ag::AgRestrictedErrorMany as Firm;
    use loco_orm_conformance::ar::assoc::f2::RestrictedChild;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `activerecord.attributes.restricted_with_error_firm.companies: "client companies"`
    let messages = Messages::new().relation_name(Firm::companies, "client companies");
    let firm = Firm::new()
        .set(Firm::name, "restrict")
        .create()
        .on(&tx)
        .await
        .unwrap();
    firm.assoc(Firm::companies)
        .create(RestrictedChild::new().set(RestrictedChild::name, "child"))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2015/0:assert",
        &firm
            .related(Firm::companies)
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    let destroyed = firm.clone().destroy().on(&tx).await;
    let errors = messages.translate::<Firm>(
        destroyed
            .as_ref()
            .err()
            .and_then(Error::validation)
            .unwrap(),
    );
    check("L2019/0:assert", &!errors.full_messages().is_empty());
    check("L2021", &errors.full_messages().first());
    check(
        "L2022",
        &Firm::query()
            .filter(Firm::name.eq("restrict"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L2023",
        &firm
            .related(Firm::companies)
            .filter(RestrictedChild::name.eq("child"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_included_in_collection_for_composite_keys() {
    let cx = Cx::new(&["cpk_authors", "cpk_books"]).await;
    let tx = cx.tx().await;
    let author = CrAuthor::query()
        .filter(CrAuthor::name.eq("Alice"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let book = author
        .related(CrAuthor::books)
        .order(CrBook::author_id)
        .order(CrBook::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let included = author
        .assoc(CrAuthor::books)
        .contains(&book)
        .on(&tx)
        .await
        .unwrap();
    check("L2036", &included);
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_for_new_record_owner_with_composite_primary_key_missing(
) {
    // Rails L2057 `assert_empty new_book.chapters`: the unloaded relation of a `Cpk::Book.new(author_id: 1)`.
    // `new_record?` and the missing `id` (L2054, L2055) hold by type: the owner is a draft that sets
    // only `author_id`.
    let cx = Cx::new(&["cpk_authors", "cpk_books"]).await;
    let tx = cx.tx().await;
    let relation = CrBook::new()
        .set(CrBook::author_id, Id::new(1))
        .related(CrBook::chapters);
    let text = relation.to_sql_inline(cx.db().dialect()).unwrap();
    let sql = Sql {
        statements: vec![text],
        binds: vec![Vec::new()],
    };
    check_relation_sql("L2057", &sql);
    // A stored chapter of the same author is not the new book's.
    let stored = CrBook::new()
        .set(CrBook::author_id, Id::new(1))
        .set(CrBook::id, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    stored
        .assoc(CrBook::chapters)
        .create(CrChapter::new().set(CrChapter::id, 100))
        .on(&tx)
        .await
        .unwrap();
    let found = relation.all().on(&tx).await.unwrap();
    found.is_empty().then_some(()).expect("no chapters");
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_failure() {
    // `firm.accounts = [Account.new]` where the account is invalid: the old member is nullified
    // first, the new one fails to save, and the whole replacement goes back with the
    // `RecordNotSaved` that names the association (`replace_with`, unit AG).
    // Not asserted: the SAVEPOINT / ROLLBACK TO SAVEPOINT statements of the Rails trace. The
    // engine's savepoint is lazy (sent only once the parent has written), so they are not
    // comparable; the values, the error and its text are.
    use loco_orm_conformance::ar::assoc::a5;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = a5::Firm::find(1).on(&tx).await.unwrap();
    let orig = firm
        .related(a5::Firm::accounts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2099",
        &Graph::create(a5::Account::new()).validate().is_err(),
    );
    check("L2100", &orig);
    let result = firm
        .assoc(a5::Firm::accounts)
        .replace_with(&orig, [a5::Account::new()])
        .on(&tx)
        .await;
    check_err("L2101", &result);
    let after = firm
        .related(a5::Firm::accounts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2105", &Relation("Account", after));
    check("L2106", &result.unwrap_err().to_string());
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_loaded_associations() {
    // Rails L2147: `company.clients.reload`, then `client_ids` twice under `assert_no_queries`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = HmFirm::find(1).on(&tx).await.unwrap();
    let company = HmFirm::query()
        .filter(HmFirm::id.eq(company.id))
        .includes(HmFirm::clients)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (_, sql) = capture(async {
        let first: Vec<_> = company.clients().iter().map(|c| c.id).collect();
        let second: Vec<_> = company.clients().iter().map(|c| c.id).collect();
        (first, second)
    })
    .await;
    check("L2150/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_with_polymorphic_has_many_with_custom_columns_name(
) {
    use loco_orm_conformance::ar::hc;
    use loco_orm_conformance::ser::Ser;
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    let post = hc::ImagePost::new()
        .set(hc::ImagePost::title, "foo")
        .set(hc::ImagePost::body, "bar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let image = hc::Image::new().create().on(&tx).await.unwrap();
    // `post.images << image`: the image takes the post's key and kind in the columns the
    // reference names (`imageable_identifier`, `imageable_class`).
    post.assoc(hc::ImagePost::images)
        .push(&image)
        .on(&tx)
        .await
        .unwrap();
    let held = post
        .related(hc::ImagePost::images)
        .order(hc::Image::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2642",
        &serde_json::json!({ "__relation": "Image", "records": crate::common::models_of(held).ser() }),
    );
    let image = hc::Image::query()
        .includes(hc::Image::imageable)
        .filter(hc::Image::id.eq(image.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    match image.imageable() {
        Some(hc::img::ImageableRecord::Post(owner)) => check("L2643", owner),
        None => check("L2643", &Option::<i64>::None),
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_dont_call_save_callbacks_twice_on_has_many() {
    // `firm.contracts.create!`: the contract's `before_save` and `after_save` run once each.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = AuFirm::find(1).on(&tx).await.expect("ok");
    take_log();
    firm.assoc(AuFirm::contracts)
        .create(AuContract::new())
        .on(&tx)
        .await
        .expect("ok");
    let ran = take_log();
    check("L2673", &count_of(&ran, "hi"));
    check("L2674", &count_of(&ran, "bye"));
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_when_not_loaded_doesn_t_load_the_records(
) {
    // `post.taggings_with_delete_all.delete_all` on an unloaded collection: one DELETE and one
    // counter UPDATE, the members never read (Rails: `assert_queries_count(2)`).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CountedTaggedPost::find(1).on(&tx).await.unwrap();
    let n = post
        .related(CountedTaggedPost::taggings_with_delete_all)
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L2775", &(n > 0));
    let (out, sql) = Box::pin(capture(async {
        post.assoc(CountedTaggedPost::taggings_with_delete_all)
            .delete_all(Dependent::DeleteAll)
            .on(&tx)
            .await
    }))
    .await;
    out.unwrap();
    check_sql("L2779", &sql);
}

#[tokio::test]
async fn associations__has_many_associations__test_association_with_extend_option() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = ExtPost::find(1).on(&tx).await.unwrap();
    let comments = post.assoc(ExtPost::comments_with_extend);
    check("L2803", &comments.author());
    check("L2804", &comments.greeting());
}

#[tokio::test]
async fn associations__has_many_associations__test_association_with_extend_option_with_multiple_extensions(
) {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = ExtPost::find(1).on(&tx).await.unwrap();
    let comments = post.assoc(ExtPost::comments_with_extend_2);
    check("L2809", &comments.author());
    check("L2810", &comments.greeting());
}

#[tokio::test]
async fn associations__has_many_associations__test_extend_option_affects_per_association() {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = ExtPost::find(1).on(&tx).await.unwrap();
    let extend = post.assoc(ExtPost::comments_with_extend);
    let extend_2 = post.assoc(ExtPost::comments_with_extend_2);
    check("L2815", &extend.author());
    check("L2816", &extend_2.author());
    check("L2817", &extend.greeting());
    check("L2818", &extend_2.greeting());
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_record_with_complex_joins() {
    // Rails L2821: a default scope that joins `categorizations` and filters on `special`, and the
    // test assigns `[]` through it.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = ScAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let post = PlainPost::filter(PlainPost::author_id.eq(david.id))
        .order(PlainPost::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let post_key = i32::try_from(*post.id.get()).unwrap();
    post.change()
        .set(
            PlainPost::type_,
            Some("PostWithSpecialCategorization".to_owned()),
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    let categorization = PostCategorization::filter(PostCategorization::category_id.eq(post_key))
        .order(PostCategorization::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    categorization
        .change()
        .set(PostCategorization::special, Some(true))
        .update()
        .on(&tx)
        .await
        .unwrap();
    let before = david
        .related(ScAuthor::posts_with_special_categorizations)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2832", &Relation("PostWithSpecialCategorization", before));
    david
        .assoc(ScAuthor::posts_with_special_categorizations)
        .replace(&[])
        .on(&tx)
        .await
        .unwrap();
    let after = david
        .related(ScAuthor::posts_with_special_categorizations)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2834", &Relation("PostWithSpecialCategorization", after));
}

#[tokio::test]
async fn associations__has_many_associations__test_raises_recordnotdestroyed_when_replaced_child_can_t_be_destroyed(
) {
    // `car.failed_bulbs = [FailedBulb.create!]` while the car's own `FailedBulb` stops its
    // destroy: `RecordNotDestroyed` naming the row, and the car keeps its child.
    // Not asserted: the SAVEPOINT statements of the Rails trace (the engine's savepoint is lazy).
    // The class prefix `Hy` of the fixture model is dropped from the produced message on this
    // side only; the recorded text is untouched.
    use loco_orm_conformance::ar::assoc::hy::{HyFailedBulb, HyFailedCar};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = HyFailedCar::new().create().on(&tx).await.unwrap();
    let original = HyFailedBulb::new()
        .set(HyFailedBulb::car_id, car.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let other = HyFailedBulb::new().create().on(&tx).await.unwrap();
    let result = car
        .assoc(HyFailedCar::failed_bulbs)
        .replace(&[other])
        .on(&tx)
        .await;
    check_err("L2887", &result);
    let car = HyFailedCar::find(car.id).on(&tx).await.unwrap();
    let kept = car
        .related(HyFailedCar::failed_bulbs)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2891", &Relation("FailedBulb", kept));
    check(
        "L2892",
        &result
            .unwrap_err()
            .to_string()
            .replace("HyFailedBulb", "FailedBulb"),
    );
    drop(original);
}

#[tokio::test]
async fn associations__has_many_associations__test_updates_counter_cache_when_default_scope_is_given(
) {
    // `DefaultRejectedTopic.create approved: true`, then `topic.approved_replies.create!` moves
    // the topic's `replies_count` by one although its default scope hides approved topics.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = HmRejectedTopic::new()
        .set(HmRejectedTopic::approved, true)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = HmRejectedTopic::unscoped()
        .find(*topic.id.get())
        .on(&tx)
        .await
        .unwrap()
        .replies_count;
    let (out, _sql) = Box::pin(capture(async {
        topic
            .assoc(HmRejectedTopic::approved_replies)
            .create(HmApprovedReply::new())
            .on(&tx)
            .await
    }))
    .await;
    out.unwrap();
    let after = HmRejectedTopic::unscoped()
        .find(*topic.id.get())
        .on(&tx)
        .await
        .unwrap()
        .replies_count;
    check(
        "L2898/1:assert_equal",
        &(after.unwrap_or(0) - before.unwrap_or(0)),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_passes_custom_context_validation_to_validate_children(
) {
    let _cx = Cx::new(&[]).await;
    // `pirate.famous_ships << ship = FamousShip.new`: unsaved, the ship has no name
    let pirate = ViFamousPirate::new();
    let held = [ViFamousShip::new()];
    let ships = || ViFamousPirate::famous_ships.holding(&held);
    check("L2917", &pirate.validate_children(ships()).is_ok());
    let conference = pirate.validate_children_in(ViFamousPirateContext::Conference, ships());
    check("L2918", &conference.is_ok());
    // The pirate fails in this context by itself too (`catchphrase`); the ship is among its errors.
    let conference = conference.unwrap_err().to_string();
    conference
        .to_lowercase()
        .contains("famous_ships is invalid")
        .then_some(())
        .expect("the ship was validated in the pirate's context");
    // `ship.errors[:name].first`: the ship was validated in the owner's context
    let ship_errors = Valid::check_in(
        &held[0],
        Some(ViFamousShipContext::Conference.context_name()),
    )
    .unwrap_err();
    check("L2919", &ship_errors.on(ViFamousShip::name).next());
}

#[tokio::test]
async fn associations__has_many_associations__test_associations_autosaves_when_object_is_already_persisted(
) {
    // `Car.create!(name: "honda") { |c| c.bulbs << bulb; c.tires << tire }`: stored records
    // attached to a new owner are linked and saved by the one save (D209).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bulb = HmBulb::new()
        .set(HmBulb::name, "defaulty")
        .create()
        .on(&tx)
        .await
        .expect("ok");
    let tire = AuTire::new().create().on(&tx).await.expect("ok");
    let car = Graph::create(AuCar::new().set(AuCar::name, "honda"))
        .has_many(AuCar::bulbs, Graph::of(&bulb))
        .has_many(AuCar::tires, Graph::of(&tire))
        .save_saved()
        .on(&tx)
        .await
        .expect("ok");
    check("L2941", &car.saved_change_to(AuCar::name));
    check(
        "L2943",
        &car.related(AuCar::bulbs).count().on(&tx).await.unwrap(),
    );
    check(
        "L2944",
        &car.related(AuCar::tires).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_association_size_calculation_works_with_default_scoped_selects_when_not_previously_fetched(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Firm.has_many :developers_with_select, -> { select("id, name, first_name") }`: `size`
    // counts the rows without reading them.
    let firm = MgFirm::new()
        .set(MgFirm::name, "Firm")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for _ in 0..5 {
        MgDeveloper::new()
            .set(MgDeveloper::name, "Developer")
            .set(MgDeveloper::firm_id, firm.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let same_firm = MgFirm::find(firm.id).on(&tx).await.unwrap();
    check(
        "L3033",
        &i64::try_from(
            same_firm
                .related(MgFirm::developers_with_select)
                .size()
                .on(&tx)
                .await
                .unwrap(),
        )
        .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_prevent_double_insertion_of_new_object_when_the_parent_association_loaded_in_the_after_save_callback(
) {
    // The bulb's `after_save` hook reads the car's bulbs (`record.car.bulbs.load`) inside the
    // write; the bulb is inserted once.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = AuCar::new().create().on(&tx).await.expect("car");
    car.assoc(AuCar::callback_bulbs)
        .create(AuCallbackBulb::new())
        .on(&tx)
        .await
        .expect("bulb");
    check(
        "L3043",
        &car.related(AuCar::callback_bulbs)
            .count()
            .on(&tx)
            .await
            .expect("count"),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_prevent_double_firing_the_before_save_callback_of_new_object_when_the_parent_association_saved_in_the_callback(
) {
    // The bulb's hook saves its car; `car.bulbs.create!` runs the hook once.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = AuCar::new().create().on(&tx).await.expect("car");
    take_log();
    car.assoc(AuCar::callback_bulbs)
        .create(AuCallbackBulb::new())
        .on(&tx)
        .await
        .expect("bulb");
    check("L3055", &count_of(&take_log(), "bulb saved the car"));
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_does_not_raise_when_association_errors_on_destroy(
) {
    // `assert_not author.destroy`: the post's `before_destroy` halts, so the destroy answers
    // an error (the observable of Rails' `false`, D407) and no author row goes.
    use loco_orm_conformance::ar::assoc::f2::AuthorWithErrorDestroyingAssociation as Author;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = Author::query().count().on(&tx).await.unwrap();
    let author = Author::query().first().on(&tx).await.unwrap().unwrap();
    author.destroy().on(&tx).await.unwrap_err();
    check(
        "L3138",
        &(Author::query().count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_reader_on_preloaded_association_with_composite_primary_key(
) {
    let cx = Cx::new(&["cpk_authors", "cpk_books"]).await;
    let tx = cx.tx().await;
    let author = CrAuthor::query()
        .filter(CrAuthor::name.eq("Alice"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let keys = |books: Vec<<CrBook as Keyed>::Key>| {
        let key = |k: <CrBook as Keyed>::Key| vec![*k.0 .0.get(), i64::from(k.0 .1)];
        books.into_iter().map(key).collect::<Vec<_>>()
    };
    let ids = author.related(CrAuthor::books).ids().on(&tx).await;
    check("L3268#0", &keys(ids.unwrap()));
    let preloaded = CrAuthor::query()
        .preload(CrAuthor::books)
        .find(author.id)
        .on(&tx)
        .await
        .unwrap();
    let ids = preloaded.books().iter().map(Keyed::key).collect();
    check("L3268#0", &keys(ids));
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_writer_with_composite_primary_key_and_string_ids(
) {
    let cx = Cx::new(&["cpk_authors", "cpk_books"]).await;
    let tx = cx.tx().await;
    // `cpk_authors(:cpk_great_author)`.
    let author = CrAuthor::find(550_090_038_i64).on(&tx).await.unwrap();
    let ids_of = |books: &[CrBook]| -> Vec<(i64, i32)> {
        let mut ids: Vec<(i64, i32)> = books
            .iter()
            .map(|book| (*book.author_id.get(), book.id))
            .collect();
        ids.sort_unstable();
        ids
    };
    let before = ids_of(&author.related(CrAuthor::books).all().on(&tx).await.unwrap());
    // Ids from params, URLs or JSON are strings: a key is its Rust type, so the caller parses
    // them into `(author_id, id)`, which is where Rails coerces them.
    let strings: Vec<[String; 2]> = before
        .iter()
        .map(|(author_id, id)| [author_id.to_string(), id.to_string()])
        .collect();
    let parsed: Vec<(Id<CrAuthor>, i32)> = strings
        .iter()
        .map(|pair| (Id::new(pair[0].parse().unwrap()), pair[1].parse().unwrap()))
        .collect();
    author
        .assoc(CrAuthor::books)
        .set_ids(parsed)
        .on(&tx)
        .await
        .unwrap();
    let author = author.reload().on(&tx).await.unwrap();
    let after = ids_of(&author.related(CrAuthor::books).all().on(&tx).await.unwrap());
    check(
        "L3278",
        &after
            .iter()
            .map(|(a, i)| vec![*a, i64::from(*i)])
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_async_load_has_many() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    // `ActiveSupport::Notifications.subscribed(.., "sql.active_record")`: the statements that
    // read the clients, and whether each ran for a `load_async` handle.
    let firm = EgFirm::find(1).on(db).await.unwrap();
    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
    let seen = std::sync::Arc::clone(&events);
    db.on_statement(move |event| {
        if event.operation() == loco_orm::Operation::Select
            && event.sql().contains("\"companies\"")
            && let Ok(mut list) = seen.lock()
        {
            list.push(event.is_async());
        }
    });
    // `firm.association(:clients).async_load_target`, then `wait_for_async_query`.
    let mut loading = firm
        .related(EgFirm::clients)
        .load_async()
        .on(db)
        .await
        .unwrap();
    loading.get().await.unwrap();
    // `assert_equal 3, firm.clients.size`, then `assert_no_queries { firm.clients[2] }`.
    let (rows, sql) = capture(async { loading.get().await.cloned() }).await;
    let rows = rows.unwrap();
    check("L3307", &rows.len());
    check("L3310", &sql.statements.len());
    check("L3310/0:refute_nil", &rows.get(2).map(AsRails));
    let seen = events.lock().map(|list| list.clone()).unwrap_or_default();
    check("L3314", &seen.len());
    check("L3315", &seen.first().copied());
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_build_with_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let college = SdCollege::new()
        .set(SdCollege::name, "UFMT")
        .create()
        .on(&tx)
        .await
        .unwrap();
    SdStudent::new()
        .set(SdStudent::active, true)
        .set(SdStudent::college_id, college.id)
        .set(SdStudent::name, "Sarah")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let through_college = college
        .related(SdCollege::students)
        .order(SdStudent::id)
        .all()
        .on(&tx)
        .await;
    let by_where = SdStudent::query()
        .filter(SdStudent::active.eq(true))
        .filter(SdStudent::college_id.eq(college.id))
        .order(SdStudent::id)
        .all()
        .on(&tx)
        .await;
    // Rails L185: `assert_equal college.students, Student.where(active: true, college_id: ..)`
    check("L185#0", &relation("Student", &through_college));
    check("L185#0", &relation("Student", &by_where));
}
