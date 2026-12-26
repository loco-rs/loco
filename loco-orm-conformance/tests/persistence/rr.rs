//! Unit RR (D219): `secure_token_test.rb`, `normalized_attribute_test.rb`, `timestamp_test.rb`
//! touch rows, `touch_later_test.rb`, `readonly_test.rb` and `locking_test.rb`'s readonly row.
//!
//! A test's id is its function name, so the rows of several Rails files live in this one module.
use loco_orm_conformance::ar::assoc::c2::CPost;
use loco_orm_conformance::ar::assoc::f1::Comment as ExtComment;
use loco_orm_conformance::ar::assoc::h1::Project as ExtProject;
use loco_orm_conformance::ar::assoc::r2::TouchDeveloper;
use loco_orm_conformance::ar::assoc::{Invoice as TlInvoice, LineItem as TlLineItem};
use loco_orm_conformance::ar::hm::HmWelcomePost;
use loco_orm_conformance::ar::lt::{LtOwner, LtPet};
use loco_orm_conformance::ar::mi::{MiOwner, MiPet};
use loco_orm_conformance::ar::rr::{
    after_touch_called, ReadonlyP, RrHappyOwner, RrHappyPet, RrHookedDeveloper, RrInitUser,
    RrInvoice, RrNormalizedAircraft, RrReadonlyNameShip, RrTopic, RrUnstampedDeveloper, RrUser,
};
use loco_orm_conformance::models::Aircraft;
use loco_orm_conformance::models::{Developer, Task};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

#[allow(
    clippy::ref_option,
    reason = "callers borrow the stored Option field whole"
)]
fn size(text: &Option<String>) -> usize {
    text.as_ref().map_or(0, String::len)
}

// ---- secure_token_test.rb ------------------------------------------------------------------

const NO_FIXTURES: &[&str] = &[];

#[tokio::test]
async fn secure_token__test_token_values_are_generated_for_specified_attributes_and_persisted_on_save(
) {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    // `@user = User.new; @user.save`
    let user = RrUser::new()
        .create()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_random_set("L13", user.token.as_deref());
    check_random_set("L14", user.auth_token.as_deref());
    check("L15", &size(&user.token));
    check("L16", &size(&user.auth_token));
}

#[tokio::test]
async fn secure_token__test_generating_token_on_initialize_does_not_affect_reading_from_the_column()
{
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    // `model.create!(token: "abc123")`: the value the caller gave replaces the generated one.
    let user = RrInitUser::new()
        .set(RrInitUser::token, "abc123")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L29", &user.token);
    check("L30", &user.reload().on(&tx).await.unwrap().token);
    check(
        "L31",
        &RrInitUser::find(user.id).on(&tx).await.unwrap().token,
    );
}

#[tokio::test]
async fn secure_token__test_generating_token_on_initialize_happens_only_once() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    // `user = model.new; user.update!(token: "    ")`: the token generated for the new record is
    // saved with it, then the blank value replaces it and nothing generates another.
    let created = RrInitUser::new().create().on(&tx).await.unwrap();
    let user = created
        .change()
        .set(RrInitUser::token, "    ")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L45", &user.token);
    check("L46", &user.reload().on(&tx).await.unwrap().token);
    check(
        "L47",
        &RrInitUser::find(user.id).on(&tx).await.unwrap().token,
    );
}

#[tokio::test]
async fn secure_token__test_regenerating_the_secure_token() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    let user = RrUser::new().create().on(&tx).await.unwrap();
    let regenerated = user.regenerate(RrUser::token).on(&tx).await.unwrap();
    let regenerated = regenerated
        .regenerate(RrUser::auth_token)
        .on(&tx)
        .await
        .unwrap();
    let was = |text: &Option<String>| text.clone().unwrap_or_default();
    check_random_differs("L69", &was(&regenerated.token), &was(&user.token));
    check_random_differs("L70", &was(&regenerated.auth_token), &was(&user.auth_token));
    check("L72", &size(&regenerated.token));
    check("L73", &size(&regenerated.auth_token));
}

#[tokio::test]
async fn secure_token__test_token_value_not_overwritten_when_present() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    let user = RrUser::new()
        .set(RrUser::token, "custom-secure-token")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L80", &user.reload().on(&tx).await.unwrap().token);
}

#[tokio::test]
async fn secure_token__test_token_on_callback() {
    let cx = Cx::new(NO_FIXTURES).await;
    let _tx = cx.tx().await;
    // `model.new`: the token is there before anything is saved.
    let draft = RrInitUser::new();
    let present = draft
        .attribute(RrInitUser::token)
        .is_some_and(|token| !token.is_empty());
    check("L99", &present);
}

// ---- normalized_attribute_test.rb ----------------------------------------------------------

const AIRCRAFT: &[&str] = &[];

/// `Time.utc(1999, 12, 31, 12, 34, 56)`.
fn time() -> NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(1999, 12, 31)
        .and_then(|d| d.and_hms_opt(12, 34, 56))
        .unwrap_or_default()
}

/// `NormalizedAircraft.create!(name: "fly HIGH", manufactured_at: @time)`.
async fn aircraft(tx: &Transaction<'_>) -> RrNormalizedAircraft {
    RrNormalizedAircraft::new()
        .set(RrNormalizedAircraft::name, "fly HIGH")
        .set(RrNormalizedAircraft::manufactured_at, time())
        .create()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn normalized_attribute__test_normalizes_value_from_create() {
    let cx = Cx::new(AIRCRAFT).await;
    let tx = cx.tx().await;
    check("L32", &aircraft(&tx).await.name);
}

#[tokio::test]
async fn normalized_attribute__test_normalizes_value_from_update() {
    let cx = Cx::new(AIRCRAFT).await;
    let tx = cx.tx().await;
    let updated = aircraft(&tx)
        .await
        .change()
        .set(RrNormalizedAircraft::name, "fly HIGHER")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L37", &updated.name);
}

#[tokio::test]
async fn normalized_attribute__test_does_not_automatically_normalize_value_from_database() {
    let cx = Cx::new(AIRCRAFT).await;
    let tx = cx.tx().await;
    let plain = Aircraft::new()
        .set(Aircraft::name, "NOT titlecase")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = RrNormalizedAircraft::find(Id::<RrNormalizedAircraft>::new(plain.id.into_inner()))
        .on(&tx)
        .await
        .unwrap();
    check("L42", &found.name);
}

#[tokio::test]
async fn normalized_attribute__test_finds_record_by_normalized_value() {
    let cx = Cx::new(AIRCRAFT).await;
    let tx = cx.tx().await;
    let made = aircraft(&tx).await;
    check("L46", &made.manufactured_at);
    // `find_by(manufactured_at: @time.to_s)`: the raw value; the column's normalizer makes it noon.
    let found = RrNormalizedAircraft::find_by(RrNormalizedAircraft::manufactured_at.eq(time()))
        .on(&tx)
        .await
        .unwrap();
    check("L47", &found);
}

#[tokio::test]
async fn normalized_attribute__test_uses_the_same_query_when_finding_record_by_nil_and_normalized_nil_values(
) {
    let cx = Cx::new(AIRCRAFT).await;
    let tx = cx.tx().await;
    // `where(name: nil)` and `where(name: "")` (which normalizes to nil) send the same statement.
    let (nil, nil_sql) = capture(
        RrNormalizedAircraft::filter(RrNormalizedAircraft::name.is_null())
            .all()
            .on(&tx),
    )
    .await;
    nil.expect("runs");
    let (blank, blank_sql) = capture(
        RrNormalizedAircraft::filter(RrNormalizedAircraft::name.eq(""))
            .all()
            .on(&tx),
    )
    .await;
    blank.expect("runs");
    check_relation_sql("L51#0", &nil_sql);
    check_relation_sql("L51#0", &blank_sql);
}

// ---- timestamp_test.rb: touch rows ---------------------------------------------------------

const TIMESTAMP_FIXTURES: &[&str] = &["developers", "owners", "pets", "toys", "cars", "tasks"];

/// The clock of the rows below (Rails' `travel_to`).
fn now() -> loco_orm::Timestamp {
    loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default()
}

/// `Time.now.prev_month`.
fn earlier() -> NaiveDateTime {
    now().naive_utc() - chrono::Duration::days(30)
}

fn stamp(at: Option<NaiveDateTime>) -> NaiveDateTime {
    at.unwrap_or_default()
}

/// `@developer = Developer.first; @developer.update_columns(updated_at: Time.now.prev_month)`.
async fn stale_developer(tx: &Transaction<'_>) -> TouchDeveloper {
    let developer = TouchDeveloper::first().on(tx).await.unwrap().unwrap();
    developer
        .change()
        .set(TouchDeveloper::legacy_updated_at, Some(earlier()))
        .update()
        .on(tx)
        .await
        .unwrap()
        .reload()
        .on(tx)
        .await
        .unwrap()
}

/// `Time.utc(2015, 2, 16, h, m, 0)`.
fn utc(hour: u32, minute: u32) -> loco_orm::Timestamp {
    chrono::NaiveDate::from_ymd_opt(2015, 2, 16)
        .and_then(|d| d.and_hms_opt(hour, minute, 0))
        .map(|d| d.and_utc())
        .unwrap_or_default()
}

#[tokio::test]
async fn timestamp__test_touching_updates_timestamp_with_given_time() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_updated_at = stamp(developer.legacy_updated_at);
    let new_time = utc(0, 0);
    let touched = developer.touch_at(new_time).on(&tx).await.unwrap();
    check_instants(
        "L93",
        Instants::NotEqual,
        previously_updated_at,
        stamp(touched.legacy_updated_at),
    );
    check_instants(
        "L94",
        Instants::Equal,
        new_time.naive_utc(),
        stamp(touched.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_touching_an_attribute_updates_timestamp() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_created_at = stamp(developer.legacy_created_at);
    let previously_updated_at = stamp(developer.legacy_updated_at);
    // `travel(1.second) { @developer.touch(:created_at) }`
    let touched = developer
        .touch_columns(TouchDeveloper::legacy_created_at)
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L105",
        Instants::NotEqual,
        previously_created_at,
        stamp(touched.legacy_created_at),
    );
    check_instants(
        "L106",
        Instants::NotEqual,
        previously_updated_at,
        stamp(touched.legacy_updated_at),
    );
    // `refute created_at_changed?` / `refute changed?`: a touch leaves nothing pending.
    check(
        "L103",
        &touched
            .change()
            .will_save_change_to(TouchDeveloper::legacy_created_at),
    );
    check("L104", &touched.change().has_changes_to_save());
}

#[tokio::test]
async fn timestamp__test_touching_update_at_attribute_as_symbol_updates_timestamp() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_updated_at = stamp(developer.legacy_updated_at);
    // `touch(:updated_at)`
    let touched = developer
        .touch_columns(TouchDeveloper::legacy_updated_at)
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L116",
        Instants::NotEqual,
        previously_updated_at,
        stamp(touched.legacy_updated_at),
    );
    // `refute updated_at_changed?` / `refute changed?`.
    check(
        "L114",
        &touched
            .change()
            .will_save_change_to(TouchDeveloper::legacy_updated_at),
    );
    check("L115", &touched.change().has_changes_to_save());
}

#[tokio::test]
async fn timestamp__test_touching_an_attribute_updates_it() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let task = Task::first().on(&tx).await.unwrap().unwrap();
    let previous_value = stamp(task.ending);
    let touched = task.touch_columns(Task::ending).on(&tx).await.unwrap();
    check_instants(
        "L123",
        Instants::NotEqual,
        previous_value,
        stamp(touched.ending),
    );
    check_in_delta("L124", now().naive_utc(), stamp(touched.ending), 1.0);
}

#[tokio::test]
async fn timestamp__test_touching_an_attribute_updates_timestamp_with_given_time() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_updated_at = stamp(developer.legacy_updated_at);
    let previously_created_at = stamp(developer.legacy_created_at);
    let new_time = utc(4, 54);
    let touched = developer
        .touch_columns_at(TouchDeveloper::legacy_created_at, new_time)
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L133",
        Instants::NotEqual,
        previously_created_at,
        stamp(touched.legacy_created_at),
    );
    check_instants(
        "L134",
        Instants::NotEqual,
        previously_updated_at,
        stamp(touched.legacy_updated_at),
    );
    check_instants(
        "L135",
        Instants::Equal,
        new_time.naive_utc(),
        stamp(touched.legacy_created_at),
    );
    check_instants(
        "L136",
        Instants::Equal,
        new_time.naive_utc(),
        stamp(touched.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_touching_many_attributes_updates_them() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let task = Task::first().on(&tx).await.unwrap().unwrap();
    let previous_starting = stamp(task.starting);
    let previous_ending = stamp(task.ending);
    let touched = task
        .touch_columns((Task::starting, Task::ending))
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L145",
        Instants::NotEqual,
        previous_starting,
        stamp(touched.starting),
    );
    check_instants(
        "L146",
        Instants::NotEqual,
        previous_ending,
        stamp(touched.ending),
    );
    check_in_delta("L147", now().naive_utc(), stamp(touched.starting), 1.0);
    check_in_delta("L148", now().naive_utc(), stamp(touched.ending), 1.0);
}

#[tokio::test]
async fn timestamp__test_saving_a_record_with_a_belongs_to_that_specifies_touching_a_specific_attribute_the_parent_should_update_that_attribute(
) {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let pet = RrHappyPet::first().on(&tx).await.unwrap().unwrap();
    let owner_id = pet.owner_id.unwrap();
    let previously_owner_happy_at =
        stamp(RrHappyOwner::find(owner_id).on(&tx).await.unwrap().happy_at);
    pet.change()
        .set(RrHappyPet::name, "Fluffy the Third")
        .update()
        .on(&tx)
        .await
        .expect("runs");
    let owner = RrHappyOwner::find(owner_id).on(&tx).await.unwrap();
    check_instants(
        "L353",
        Instants::NotEqual,
        previously_owner_happy_at,
        stamp(owner.happy_at),
    );
}

#[tokio::test]
async fn timestamp__test_saving_when_record_timestamps_is_false_doesnt_update_its_timestamp() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    // `Developer.record_timestamps = false`: a model that does not stamp on save.
    let developer = RrUnstampedDeveloper::first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let developer = developer
        .change()
        .set(RrUnstampedDeveloper::legacy_updated_at, Some(earlier()))
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    let previously_updated_at = stamp(developer.legacy_updated_at);
    let saved = developer
        .change()
        .set(RrUnstampedDeveloper::name, "John Smith")
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L73",
        Instants::Equal,
        previously_updated_at,
        stamp(saved.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_saving_when_instance_record_timestamps_is_false_doesnt_update_its_timestamp(
) {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_updated_at = stamp(developer.legacy_updated_at);
    // `@developer.record_timestamps = false`: this one write leaves the stamps alone; the model's
    // own setting is untouched.
    check("L80", &<TouchDeveloper as Model>::RECORD_TIMESTAMPS);
    let saved = developer
        .change()
        .set(TouchDeveloper::name, "John Smith")
        .no_touch()
        .update()
        .on(&tx)
        .await
        .unwrap()
        .reload()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L85",
        Instants::Equal,
        previously_updated_at,
        stamp(saved.legacy_updated_at),
    );
}

// ---- touch_later_test.rb -------------------------------------------------------------------

const TOUCH_LATER: &[&str] = &["nodes", "trees", "owners", "pets"];

/// `Time.now.utc - 25.days`.
fn long_ago() -> NaiveDateTime {
    now().naive_utc() - chrono::Duration::days(25)
}

#[tokio::test]
async fn touch_later__test_touch_later_dont_hit_the_db() {
    let cx = Cx::at(TOUCH_LATER, now()).await;
    let tx = cx.tx().await;
    let invoice = RrInvoice::new().create().on(&tx).await.unwrap();
    let (touched, sql) = capture(invoice.touch_later().on(&tx)).await;
    touched.expect("runs");
    check("L105", &sql.statements.len());
}

#[tokio::test]
async fn touch_later__test_touch_later_update_the_attributes() {
    let cx = Cx::at(TOUCH_LATER, now()).await;
    let tx = cx.tx().await;
    let time = long_ago();
    let topic = RrTopic::new()
        .set(RrTopic::updated_at, time)
        .set(RrTopic::created_at, time)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check_instants("L43", Instants::Equal, time, stamp(topic.updated_at));
    check_instants("L44", Instants::Equal, time, stamp(topic.created_at));
    // `Topic.transaction do .. end`
    let block = tx.begin_savepoint().await.unwrap();
    let touched = topic
        .touch_columns_later(RrTopic::created_at)
        .on(&block)
        .await
        .unwrap();
    check_instants("L48", Instants::NotEqual, time, stamp(touched.updated_at));
    check_instants("L49", Instants::NotEqual, time, stamp(touched.created_at));
    let inside = topic.reload().on(&block).await.unwrap();
    check_instants("L51", Instants::Equal, time, stamp(inside.updated_at));
    check_instants("L52", Instants::Equal, time, stamp(inside.created_at));
    block.commit().await.expect("runs");
    let after = topic.reload().on(&tx).await.unwrap();
    check_instants("L54", Instants::NotEqual, time, stamp(after.updated_at));
    check_instants("L55", Instants::NotEqual, time, stamp(after.created_at));
}

#[tokio::test]
async fn touch_later__test_touch_touches_immediately() {
    let cx = Cx::at(TOUCH_LATER, now()).await;
    let tx = cx.tx().await;
    let time = long_ago();
    let topic = RrTopic::new()
        .set(RrTopic::updated_at, time)
        .set(RrTopic::created_at, time)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check_instants("L61", Instants::Equal, time, stamp(topic.updated_at));
    check_instants("L62", Instants::Equal, time, stamp(topic.created_at));
    let block = tx.begin_savepoint().await.unwrap();
    topic
        .touch_columns_later(RrTopic::created_at)
        .on(&block)
        .await
        .expect("runs");
    topic.touch().on(&block).await.expect("runs");
    let inside = topic.reload().on(&block).await.unwrap();
    check_instants("L68", Instants::NotEqual, time, stamp(inside.updated_at));
    check_instants("L69", Instants::NotEqual, time, stamp(inside.created_at));
    block.commit().await.expect("runs");
}

#[tokio::test]
async fn touch_later__test_touch_touches_immediately_with_a_custom_time() {
    let cx = Cx::at(TOUCH_LATER, now()).await;
    let tx = cx.tx().await;
    let time = long_ago();
    let topic = RrTopic::new()
        .set(RrTopic::updated_at, time)
        .set(RrTopic::created_at, time)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check_instants("L90", Instants::Equal, time, stamp(topic.updated_at));
    check_instants("L91", Instants::Equal, time, stamp(topic.created_at));
    let block = tx.begin_savepoint().await.unwrap();
    topic
        .touch_columns_later(RrTopic::created_at)
        .on(&block)
        .await
        .expect("runs");
    let two_days_ago = now() - chrono::Duration::days(2);
    topic.touch_at(two_days_ago).on(&block).await.expect("runs");
    let inside = topic.reload().on(&block).await.unwrap();
    check_instants(
        "L98",
        Instants::Equal,
        two_days_ago.naive_utc(),
        stamp(inside.updated_at),
    );
    check_instants(
        "L99",
        Instants::Equal,
        two_days_ago.naive_utc(),
        stamp(inside.created_at),
    );
    block.commit().await.expect("runs");
}

// ---- readonly_test.rb ----------------------------------------------------------------------

const READONLY: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "comments",
    "developers",
    "projects",
    "developers_projects",
    "people",
    "readers",
];

#[tokio::test]
async fn readonly__test_find_with_readonly_option() {
    let cx = Cx::new(READONLY).await;
    let tx = cx.tx().await;
    let ordered = || Developer::query().order(Developer::id);
    let count = Developer::query().count().on(&tx).await.unwrap();
    // `Developer.all.each { |d| assert_not d.readonly? }`; one check per stored developer.
    let plain = ordered().all().on(&tx).await.unwrap();
    // `Developer.readonly(false)`
    let writable = ordered().readonly().writable().all().on(&tx).await.unwrap();
    // `Developer.readonly(true)` and `Developer.readonly`
    let frozen = ordered().readonly().all().on(&tx).await.unwrap();
    for at in 0..usize::try_from(count).unwrap() {
        check(&format!("L81#{at}"), &plain[at].readonly_p());
        check(&format!("L83#{at}"), &writable[at].readonly_p());
        check(&format!("L84#{at}"), &frozen[at].readonly_p());
        check(&format!("L85#{at}"), &frozen[at].readonly_p());
    }
    // `Developer.all.tap { |rel| assert_not rel.readonly? }`
    check("L82", &ordered().readonly_value());
    // `Developer.readonly.tap { |rel| assert_predicate rel, :readonly? }`
    check(
        "L86",
        &(ordered().readonly().readonly_value() == Some(true)),
    );
}

#[tokio::test]
async fn readonly__test_has_many_find_readonly() {
    let cx = Cx::new(READONLY).await;
    let tx = cx.tx().await;
    let post = HmWelcomePost::find(Id::new(1)).on(&tx).await.unwrap();
    let comments = || post.related(HmWelcomePost::comments);
    // `assert_not_empty post.comments`
    let (rows, sql) = capture(comments().all().on(&tx)).await;
    let rows = rows.unwrap();
    check_relation_sql("L99", &sql);
    check_held("L99#0", &["refute_empty"], !rows.is_empty());
    // `post.comments.any?(&:readonly?)`, `post.comments.to_a.any?(&:readonly?)`
    check("L100", &rows.iter().any(ReadonlyP::readonly_p));
    let listed = comments().all().on(&tx).await.unwrap();
    check("L101", &listed.iter().any(ReadonlyP::readonly_p));
    // `assert post.comments.readonly(true).all?(&:readonly?)`
    let frozen = comments().readonly().all().on(&tx).await.unwrap();
    check("L102", &frozen.iter().all(ReadonlyP::readonly_p));
}

#[tokio::test]
async fn readonly__test_has_many_with_through_is_not_implicitly_marked_readonly() {
    let cx = Cx::new(READONLY).await;
    let tx = cx.tx().await;
    let post = CPost::find(Id::new(1)).on(&tx).await.unwrap();
    // `assert people = Post.find(1).people`
    let (people, sql) = capture(post.related(CPost::people).all().on(&tx)).await;
    check_relation_sql("L106", &sql);
    let people = people.unwrap();
    // `assert_not people.any?(&:readonly?)`, over the reader the fixtures give the post.
    check(
        "L107",
        &(people.is_empty() || people.iter().any(ReadonlyP::readonly_p)),
    );
}

/// `readonly?` of the rows read through an extended collection.
trait RowReadonly {
    fn row_readonly(&self) -> bool;
}
impl RowReadonly for ExtProject {
    fn row_readonly(&self) -> bool {
        false
    }
}
impl RowReadonly for ExtComment {
    fn row_readonly(&self) -> bool {
        false
    }
}
impl<T> RowReadonly for loco_orm::Readonly<T> {
    fn row_readonly(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn readonly__test_association_collection_method_missing_scoping_not_readonly() {
    use loco_orm_conformance::ar::assoc::hb::{CommentAllAs, ExtDeveloper, ExtPost, ProjectAllAs};
    let cx = Cx::new(READONLY).await;
    let tx = cx.tx().await;
    let developer = ExtDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    let post = ExtPost::find(Id::new(1)).on(&tx).await.unwrap();
    let projects = || developer.assoc(ExtDeveloper::projects).query();
    let comments = || post.assoc(ExtPost::comments).query();
    let via_method = projects()
        .all_as_method()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L152", &!via_method.row_readonly());
    let via_scope = projects()
        .all_as_scope()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L153", &!via_scope.row_readonly());
    let comment_method = comments()
        .all_as_method()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L155", &!comment_method.row_readonly());
    let comment_scope = comments()
        .all_as_scope()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L156", &!comment_scope.row_readonly());
}

// ---- gaps of the touch family --------------------------------------------------------------

#[tokio::test]
async fn touch_later__test_touch_later_an_association_dont_autosave_parent() {
    let cx = Cx::at(TOUCH_LATER, now()).await;
    let tx = cx.tx().await;
    let time = long_ago();
    // `LineItem.create!(amount: 1)`, `Invoice.create!(line_items: [line_item])`,
    // `invoice.touch(time: time)`.
    let item = TlLineItem::new()
        .set(TlLineItem::amount, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let invoice = TlInvoice::new().create().on(&tx).await.unwrap();
    let item = item
        .change()
        .set(TlLineItem::invoice_id, invoice.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    invoice
        .touch_at(time.and_utc())
        .on(&tx)
        .await
        .expect("runs");
    // `Invoice.transaction do .. end`: the child's update queues the parent's touch, so the
    // parent still reads the old stamp inside the block.
    let block = tx.begin_savepoint().await.unwrap();
    item.change()
        .set(TlLineItem::amount, 2)
        .update()
        .on(&block)
        .await
        .unwrap();
    let inside = invoice.reload().on(&block).await.unwrap();
    check_instants("L81", Instants::Equal, time, stamp(inside.updated_at));
    block.commit().await.expect("runs");
    // The queued touch went out before the commit.
    let after = invoice.reload().on(&tx).await.unwrap();
    check_instants("L84", Instants::NotEqual, time, stamp(after.updated_at));
}

#[tokio::test]
async fn touch_later__test_touching_through_nested_attributes_with_before_committed_on_all_records()
{
    // `ActiveRecord.before_committed_on_all_records = true`: the nested pet's `touch: true` reaches
    // the owner. loco-orm's graph update runs the pet's own update, so the owner is always touched
    // (the `without_` row, where Rails touches a second copy, is `before-committed-all-records`).
    let run = match loco_orm_conformance::oracle::Dialect::current() {
        loco_orm_conformance::oracle::Dialect::Postgres => 1_796_486_455,
        loco_orm_conformance::oracle::Dialect::Sqlite => 1_796_231_118,
    };
    let cx = Cx::at(
        &["owners", "pets"],
        loco_orm::Timestamp::from_timestamp(run, 0).unwrap_or_default(),
    )
    .await;
    let tx = cx.tx().await;
    let time = loco_orm::Timestamp::from_timestamp(run - 25 * 86_400, 0).unwrap_or_default();
    // `owner.touch(time: time)`
    let owner = MiOwner::find(Id::<MiOwner>::new(1))
        .on(&tx)
        .await
        .unwrap()
        .touch_at(time)
        .on(&tx)
        .await
        .unwrap();
    let stamped = MiOwner::find(owner.owner_id).on(&tx).await.unwrap();
    let stamped_at = stamped.updated_at.unwrap();
    // `assert_equal time.to_i, owner.reload.updated_at.to_i` (an instant the clock produced: volatile)
    check_instants("L157", Instants::Equal, stamped_at, time.naive_utc());
    // `owner.update pets_attributes: { "0" => { id: "1", name: "Alfred" } }`
    let pet = MiPet::find(Id::<MiPet>::new(1)).on(&tx).await.unwrap();
    // `owner.update` is its own transaction (a savepoint under the harness's), and the touch the
    // pet queued goes out when it ends well (Rails `before_committed!`)
    tx.transaction(async |sp| {
        Graph::of(&owner)
            .has_many(
                MiOwner::pets,
                Graph::update(pet.change().set(MiPet::name, "Alfred")),
            )
            .save()
            .on(sp)
            .await
    })
    .await
    .unwrap();
    let touched = MiOwner::find(owner.owner_id).on(&tx).await.unwrap();
    // `refute_equal time.to_i, owner.reload.updated_at.to_i`
    check_instants(
        "L161",
        Instants::NotEqual,
        touched.updated_at.unwrap(),
        stamped_at,
    );
}

// ---- locking_test.rb: attr_readonly --------------------------------------------------------

#[tokio::test]
async fn locking__test_readonly_attributes() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    // `ReadonlyNameShip.readonly_attributes`
    let readonly: Vec<&str> = <RrReadonlyNameShip as Model>::COLUMNS
        .iter()
        .filter(|column| column.readonly)
        .map(|column| column.name)
        .collect();
    check("L482", &readonly);
    let ship = RrReadonlyNameShip::new()
        .set(RrReadonlyNameShip::name, "unchangeable name")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L486", &ship.reload().on(&tx).await.unwrap().name);
    // loco-orm/tests/ui/rr_readonly_attribute.rs is the program that does not compile.
    unchecked(
        "L488",
        &["assert_raises"],
        "a changeset has no setter for a `#[column(readonly)]` column",
    );
    check("L492", &ship.reload().on(&tx).await.unwrap().name);
}

// ---- no_touching: a guard value, not a block over class state ----------------------------------

#[tokio::test]
async fn timestamp__test_touching_a_no_touching_object() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_updated_at = stamp(developer.legacy_updated_at);
    {
        // `Developer.no_touching do .. end`
        let guard = tx.no_touching::<TouchDeveloper>();
        check("L157", &guard.no_touching_for::<TouchDeveloper>());
        check("L158", &!guard.no_touching_for::<LtOwner>());
        developer.touch().on(&guard).await.expect("touch");
    }
    check("L162", &!tx.no_touching_for::<TouchDeveloper>());
    check("L163", &!tx.no_touching_for::<LtOwner>());
    let after = developer.reload().on(&tx).await.unwrap();
    check_instants(
        "L164",
        Instants::Equal,
        previously_updated_at,
        stamp(after.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_touching_related_objects() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let owner = LtOwner::first().on(&tx).await.unwrap().unwrap();
    let previously_updated_at = stamp(owner.updated_at);
    let pet = LtPet::filter(LtPet::owner_id.eq(owner.owner_id))
        .order(LtPet::pet_id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `Owner.no_touching { @owner.pets.first.touch }`
    pet.touch()
        .on(&tx.no_touching::<LtOwner>())
        .await
        .expect("touch");
    let after = owner.reload().on(&tx).await.unwrap();
    check_instants(
        "L175",
        Instants::Equal,
        previously_updated_at,
        stamp(after.updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_global_no_touching() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = stale_developer(&tx).await;
    let previously_updated_at = stamp(developer.legacy_updated_at);
    {
        // `ActiveRecord::Base.no_touching do .. end`
        let guard = tx.no_touching_all();
        check("L180", &guard.no_touching_for::<TouchDeveloper>());
        check("L181", &guard.no_touching_for::<LtOwner>());
        developer.touch().on(&guard).await.expect("touch");
    }
    check("L185", &!tx.no_touching_for::<TouchDeveloper>());
    check("L186", &!tx.no_touching_for::<LtOwner>());
    let after = developer.reload().on(&tx).await.unwrap();
    check_instants(
        "L187",
        Instants::Equal,
        previously_updated_at,
        stamp(after.legacy_updated_at),
    );
}

#[tokio::test]
async fn timestamp__test_no_touching_threadsafe() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    // Rails holds the block in another thread. Here the guard is a value one task holds; the
    // executor every other task uses is not guarded.
    let guard = tx.no_touching::<TouchDeveloper>();
    check("L193", &guard.no_touching_for::<TouchDeveloper>());
    check("L199", &!tx.no_touching_for::<TouchDeveloper>());
}

#[tokio::test]
async fn timestamp__test_no_touching_with_callbacks() {
    let cx = Cx::at(TIMESTAMP_FIXTURES, now()).await;
    let tx = cx.tx().await;
    let developer = RrHookedDeveloper::first().on(&tx).await.unwrap().unwrap();
    // `klass.no_touching do developer.touch; assert_not developer.after_touch_called end`
    developer
        .touch()
        .on(&tx.no_touching::<RrHookedDeveloper>())
        .await
        .expect("touch");
    check("L217", &after_touch_called());
}

#[tokio::test]
async fn touch_later__test_touch_later_respects_no_touching_policy() {
    let cx = Cx::at(TOUCH_LATER, now()).await;
    let tx = cx.tx().await;
    let time = long_ago();
    let topic = RrTopic::new()
        .set(RrTopic::updated_at, time)
        .set(RrTopic::created_at, time)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Topic.no_touching do topic.touch_later end`
    let touched = topic
        .touch_later()
        .on(&tx.no_touching::<RrTopic>())
        .await
        .unwrap();
    check_instants("L37", Instants::Equal, time, stamp(touched.updated_at));
}

// `posts(:welcome).people.find(1) / .first / .last` return plain model rows: a read-only row
// would be a `Readonly<T>`, which is not a `Model`, so the bound is the `assert_not readonly?`.
const fn plain_row<T: loco_orm::Model>(_row: &T) -> bool {
    true
}

#[tokio::test]
async fn readonly__test_has_many_with_through_is_not_implicitly_marked_readonly_while_finding_by_id(
) {
    let cx = Cx::new(READONLY).await;
    let tx = cx.tx().await;
    let post = CPost::find(Id::new(1)).on(&tx).await.unwrap();
    let person = post
        .related(CPost::people)
        .find(Id::new(1))
        .on(&tx)
        .await
        .unwrap();
    check("L111", &plain_row(&person));
}

#[tokio::test]
async fn readonly__test_has_many_with_through_is_not_implicitly_marked_readonly_while_finding_first(
) {
    let cx = Cx::new(READONLY).await;
    let tx = cx.tx().await;
    let post = CPost::find(Id::new(1)).on(&tx).await.unwrap();
    let person = post
        .related(CPost::people)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L115", &plain_row(&person));
}

#[tokio::test]
async fn readonly__test_has_many_with_through_is_not_implicitly_marked_readonly_while_finding_last()
{
    let cx = Cx::new(READONLY).await;
    let tx = cx.tx().await;
    let post = CPost::find(Id::new(1)).on(&tx).await.unwrap();
    let person = post
        .related(CPost::people)
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L119", &plain_row(&person));
}
