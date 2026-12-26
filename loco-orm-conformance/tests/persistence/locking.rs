//! `locking_test.rb`.
//!
//! Worked examples for row locks and optimistic locking. `person.with_lock { .. }` is a
//! transaction block that first re-reads the row `FOR UPDATE` (`Locked::find`), then
//! writes through the row it got back.
//!
//! Optimistic locking is `#[lock_version]` on the hand-written `ar::Person` (D82): a stale
//! `update`, `delete` or `touch` is `Error::Stale`. Rails assertions on dirty tracking,
//! `StaleObjectError#record` or an unsaved record's lock are left out, with a comment.

use loco_orm_conformance::ar::Person;
use loco_orm_conformance::models::People;
use loco_orm_conformance::oracle::{check_err, check_held, check_instants, Instants};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["people"];

/// Rails' `raise "oops"`: the block's own error next to the ORM's.
#[derive(Debug)]
enum Oops {
    Orm(#[allow(dead_code)] Error),
    Raised,
}

impl From<Error> for Oops {
    fn from(e: Error) -> Self {
        Self::Orm(e)
    }
}

#[tokio::test]
async fn locking__test_with_lock_commits_transaction() {
    // SQLite renders `lock` as nothing, as Rails does (D85).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let written = tx
        .transaction(async |sp| {
            // `with_lock` is `lock!` (a `FOR UPDATE` re-read) and the block.
            let person = People::query().lock().find(Id::new(1)).on(sp).await?;
            person
                .change()
                .set(People::first_name, "fooman")
                .update()
                .on(sp)
                .await
        })
        .await;
    written.unwrap();
    let person = People::find(Id::new(1)).on(&tx).await;
    check("L765", &person.map(|p| p.first_name));
}

#[tokio::test]
async fn locking__test_with_lock_rolls_back_transaction() {
    // SQLite renders `lock` as nothing, as Rails does (D85).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let block: Result<(), Oops> = tx
        .transaction(async |sp| {
            let person = People::query().lock().find(Id::new(1)).on(sp).await?;
            person
                .change()
                .set(People::first_name, "fooman")
                .update()
                .on(sp)
                .await?;
            Err(Oops::Raised)
        })
        .await;
    // `rescue nil`: the block's own error is expected, and what is checked is what was kept.
    block.unwrap_err();
    let person = People::find(Id::new(1)).on(&tx).await;
    check("L776", &person.map(|p| p.first_name));
}

#[tokio::test]
async fn locking__test_lock_existing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    let p2 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L80", &p1.lock_version);
    check("L81", &p2.lock_version);

    let p1 = p1
        .change()
        .set(Person::first_name, "stu")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L85", &p1.lock_version);
    check("L86", &p2.lock_version);

    let saved = p2
        .change()
        .set(Person::first_name, "sue")
        .update()
        .on(&tx)
        .await;
    check_err("L89", &saved);
}

#[tokio::test]
async fn locking__test_lock_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    let p2 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L96", &p1.lock_version);
    check("L97", &p2.lock_version);

    let p1 = p1
        .change()
        .set(Person::first_name, "stu")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L101", &p1.lock_version);
    check("L102", &p2.lock_version);

    let destroyed = p2.destroy().on(&tx).await;
    check_err("L104", &destroyed);

    // `assert p1.destroy` is the destroyed record: the row as it stood.
    let snapshot = People::find(Id::new(1)).on(&tx).await.unwrap();
    check("L106", &snapshot);
    p1.destroy().on(&tx).await.unwrap();
    // `frozen?` (L107) holds by construction, `delete` consumes the record; `destroyed?` is
    // the row being gone.
    let remaining = People::filter(People::id.eq(Id::new(1)))
        .count()
        .on(&tx)
        .await;
    check("L108", &remaining.map(|n| n == 0));
    let found = Person::find(Id::new(1)).on(&tx).await;
    check_err("L109", &found);
}

#[tokio::test]
async fn locking__test_lock_repeating() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    let p2 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L115", &p1.lock_version);
    check("L116", &p2.lock_version);

    let p1 = p1
        .change()
        .set(Person::first_name, "stu")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L120", &p1.lock_version);
    check("L121", &p2.lock_version);

    let first = p2
        .clone()
        .change()
        .set(Person::first_name, "sue")
        .update()
        .on(&tx)
        .await;
    check_err("L124", &first);
    // Still stale on the second try: failing does not refresh the copy in hand.
    let second = p2
        .change()
        .set(Person::first_name, "sue2")
        .update()
        .on(&tx)
        .await;
    check_err("L126", &second);
}

#[tokio::test]
async fn locking__test_lock_new() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // L131 reads the lock of an unsaved `Person.new`, which has no counterpart.
    let p1 = Person::new()
        .set(Person::first_name, "anika2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let p2 = Person::find(p1.id).on(&tx).await.unwrap();
    check("L136", &p1.lock_version);
    check("L137", &p2.lock_version);

    let p1 = p1
        .change()
        .set(Person::first_name, "anika3")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L141", &p1.lock_version);
    check("L142", &p2.lock_version);

    let saved = p2
        .change()
        .set(Person::first_name, "sue")
        .update()
        .on(&tx)
        .await;
    check_err("L145", &saved);
}

#[tokio::test]
async fn locking__test_lock_exception_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // L150 reads the lock of an unsaved `Person.new`, which has no counterpart.
    let p1 = Person::new()
        .set(Person::first_name, "mira2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let p2 = Person::find(p1.id).on(&tx).await.unwrap();
    check("L155", &p1.lock_version);
    check("L156", &p2.lock_version);

    p1.change()
        .set(Person::first_name, "mira3")
        .update()
        .on(&tx)
        .await
        .unwrap();
    // `assert_same error.record, p2` (L163) has no counterpart: `Error::Stale` names the
    // model and key, not the record.
    let saved = p2
        .change()
        .set(Person::first_name, "sue")
        .update()
        .on(&tx)
        .await;
    check_err("L162", &saved);
}

#[tokio::test]
async fn locking__test_lock_new_when_explicitly_passing_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::new()
        .set(Person::first_name, "Douglas Adams")
        .set(Person::lock_version, 42)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L175", &p1.lock_version);
}

#[tokio::test]
async fn locking__test_touch_existing_lock() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L180", &p1.lock_version);

    // L185-187 ask Rails' dirty tracking (`changed?`, `saved_changes`); not ported.
    let p1 = p1.touch().on(&tx).await.unwrap();
    check("L184", &p1.lock_version);

    // L185-187 on a second touch: nothing pending, and what the touch saved.
    let touched = p1.touch_saved().on(&tx).await.unwrap();
    check("L186", &touched.has_saved_changes());
    let mut keys: Vec<&str> = touched
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    check("L187", &keys);
    check(
        "L185",
        &!touched.into_record().change().has_changes_to_save(),
    );
}

#[tokio::test]
async fn locking__test_touch_stale_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new()
        .set(Person::first_name, "Mehmet Emin")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stale = Person::find(person.id).on(&tx).await.unwrap();
    person
        .change()
        .set(Person::gender, "M")
        .update()
        .on(&tx)
        .await
        .unwrap();

    // L199 (`saved_changes?`) is dirty tracking; not ported.
    let touched = stale.touch().on(&tx).await;
    check_err("L195", &touched);
    // `assert_not_predicate stale_person, :saved_changes?`: the failed touch saved nothing.
    check("L199", &touched.is_err());
}

#[tokio::test]
async fn locking__test_lock_column_name_existing() {
    use loco_orm_conformance::ar::LockedLegacyThing;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let id = Id::new(loco_orm_conformance::fixtures::legacy_things::OBTUSE);
    let t1 = LockedLegacyThing::find(id).on(&tx).await.unwrap();
    let t2 = LockedLegacyThing::find(id).on(&tx).await.unwrap();
    check("L257", &t1.version);
    check("L258", &t2.version);
    let t1 = t1
        .change()
        .set(LockedLegacyThing::tps_report_number, 700)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L262", &t1.version);
    check("L263", &t2.version);
    let stale = t2
        .change()
        .set(LockedLegacyThing::tps_report_number, 800)
        .update()
        .on(&tx)
        .await;
    check_err("L266", &stale);
}

#[tokio::test]
async fn locking__test_touch_stale_object_with_lock_without_default() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .set(LockedWithoutDefault::title, "title1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stale = LockedWithoutDefault::find(t1.id).on(&tx).await.unwrap();
    t1.change()
        .set(LockedWithoutDefault::title, "title2")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let touched = stale.touch().on(&tx).await;
    check_err("L341", &touched);
    // L345 (`saved_changes?`) is dirty tracking; not ported.
}

/// `assert_queries_count(3)` counts the `SAVEPOINT` and `RELEASE` around one statement (the
/// test runs in a transaction); a write without hooks is that one statement here (`WRAP`, D170).
const WRAP: usize = 2;

#[tokio::test]
async fn locking__test_lock_without_default_queries_count() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .set(LockedWithoutDefault::title, "title1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L406", &t1.title);
    check("L407", &t1.lock_version.unwrap_or(0));
    let (t1, sql) = capture(
        t1.change()
            .set(LockedWithoutDefault::title, "title2")
            .update()
            .on(&tx),
    )
    .await;
    check("L409", &(sql.statements.len() + WRAP));
    let t1 = LockedWithoutDefault::find(t1.unwrap().id)
        .on(&tx)
        .await
        .unwrap();
    check("L412", &t1.title);
    check("L413", &t1.lock_version.unwrap_or(0));
    let (t2, sql) = capture(
        LockedWithoutDefault::new()
            .set(LockedWithoutDefault::title, "title1")
            .create()
            .on(&tx),
    )
    .await;
    check("L417", &(sql.statements.len() + WRAP));
    let t2 = LockedWithoutDefault::find(t2.unwrap().id)
        .on(&tx)
        .await
        .unwrap();
    check("L420", &t2.title);
    check("L421", &t2.lock_version.unwrap_or(0));
}

#[tokio::test]
async fn locking__test_lock_with_custom_column_without_default_queries_count() {
    use loco_orm_conformance::ar::LockedWithCustomColumn;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithCustomColumn::new()
        .set(LockedWithCustomColumn::title, "title1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L463", &t1.title);
    check("L464", &t1.custom_lock_version.unwrap_or(0));
    let (t1, sql) = capture(
        t1.change()
            .set(LockedWithCustomColumn::title, "title2")
            .update()
            .on(&tx),
    )
    .await;
    check("L466", &(sql.statements.len() + WRAP));
    let t1 = LockedWithCustomColumn::find(t1.unwrap().id)
        .on(&tx)
        .await
        .unwrap();
    check("L469", &t1.title);
    check("L470", &t1.custom_lock_version.unwrap_or(0));
    let (t2, sql) = capture(
        LockedWithCustomColumn::new()
            .set(LockedWithCustomColumn::title, "title1")
            .create()
            .on(&tx),
    )
    .await;
    check("L474", &(sql.statements.len() + WRAP));
    let t2 = LockedWithCustomColumn::find(t2.unwrap().id)
        .on(&tx)
        .await
        .unwrap();
    check("L477", &t2.title);
    check("L478", &t2.custom_lock_version.unwrap_or(0));
}

// ---- batch D ----------------------------------------------------------------------------

#[tokio::test]
async fn locking__test_explicit_update_lock_column_raise_error() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::find(Id::new(1)).on(&tx).await.unwrap();
    // `person.lock_version = 42; person.save`: the assigned version is the one the row must
    // hold, and it holds 0, so the write is stale. `lock_version_changed?` (L248) is dirty
    // tracking.
    let saved = person
        .change()
        .set(Person::first_name, "Douglas Adams")
        .expect_lock_version(42)
        .update()
        .on(&tx)
        .await;
    check_err("L244", &saved);
}

#[tokio::test]
async fn locking__test_update_without_attributes_does_not_only_update_lock_version() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::new()
        .set(Person::first_name, "anika")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let lock_version = p1.lock_version;
    // `p1.save` with nothing changed writes nothing, so the version stays.
    let saved = p1.change().update().on(&tx).await.unwrap();
    let reloaded = saved.reload().on(&tx).await.unwrap();
    check("L504", &(reloaded.lock_version == lock_version));
}

#[tokio::test]
async fn locking__test_destroy_stale_object() {
    use loco_orm_conformance::ar::LockedWithoutDefault;
    let cx = Cx::new(&["legacy_things"]).await;
    let tx = cx.tx().await;
    let t1 = LockedWithoutDefault::new()
        .set(LockedWithoutDefault::title, "title1")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stale = LockedWithoutDefault::find(t1.id).on(&tx).await.unwrap();
    let stale_id = stale.id;
    t1.change()
        .set(LockedWithoutDefault::title, "title2")
        .update()
        .on(&tx)
        .await
        .unwrap();
    let destroyed = stale.destroy().on(&tx).await;
    check_err("L665", &destroyed);
    // `assert_not_predicate stale_object, :destroyed?`: the row is still there.
    let still = LockedWithoutDefault::find(stale_id).on(&tx).await;
    check("L669", &still.map(|_| true));
}

async fn find_locked(tx: &Transaction<'_>) -> Result<People> {
    tx.transaction(async |sp| People::query().lock().find(Id::new(1)).on(sp).await)
        .await
}

#[tokio::test]
async fn locking__test_typical_find_with_lock() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L714", &find_locked(&tx).await);
}

#[tokio::test]
async fn locking__test_eager_find_with_lock() {
    // PostgreSQL refuses `FOR UPDATE` on an outer join; Rails skips it there.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L725", &find_locked(&tx).await);
}

#[tokio::test]
async fn locking__test_lock_does_not_raise_when_the_object_is_not_dirty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `person.lock!`: the `FOR UPDATE` re-read of a row nothing has changed.
    check("L735", &find_locked(&tx).await);
}

// ---- unit LT (D189) ---------------------------------------------------------------------------

use loco_orm::raw;
use loco_orm_conformance::ar::lt::{
    LtCar, LtCountedPerson, LtCtCar, LtCtWheel, LtCtWheelable, LtDependentPerson, LtLegacyThing,
    LtReference, LtStringKey, LtWheel, LtWheelWheelable,
};
use loco_orm_conformance::fixtures::{references, string_key_objects};

#[tokio::test]
async fn locking__test_quote_value_passed_lock_col() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let p1 = Person::find(Id::new(1)).on(&tx).await.unwrap();
    check("L36", &p1.lock_version);
    let p1 = p1
        .change()
        .set(Person::first_name, "anika2")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L41", &p1.lock_version);
}

#[tokio::test]
async fn locking__test_non_integer_lock_existing() {
    let cx = Cx::new(&["string_key_objects"]).await;
    let tx = cx.tx().await;
    let key = string_key_objects::FIRST.to_owned();
    let s1 = LtStringKey::find(key.clone()).on(&tx).await.unwrap();
    let s2 = LtStringKey::find(key).on(&tx).await.unwrap();
    check("L47", &s1.lock_version);
    check("L48", &s2.lock_version);

    let s1 = s1
        .change()
        .set(LtStringKey::name, "updated record")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L52", &s1.lock_version);
    check("L53", &s2.lock_version);

    let stale = s2
        .change()
        .set(LtStringKey::name, "doubly updated record")
        .update()
        .on(&tx)
        .await;
    check_err("L56", &stale);
}

#[tokio::test]
async fn locking__test_non_integer_lock_destroy() {
    let cx = Cx::new(&["string_key_objects"]).await;
    let tx = cx.tx().await;
    let key = string_key_objects::FIRST.to_owned();
    let s1 = LtStringKey::find(key.clone()).on(&tx).await.unwrap();
    let s2 = LtStringKey::find(key.clone()).on(&tx).await.unwrap();
    check("L62", &s1.lock_version);
    check("L63", &s2.lock_version);

    let s1 = s1
        .change()
        .set(LtStringKey::name, "updated record")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L67", &s1.lock_version);
    check("L68", &s2.lock_version);
    let stale = s2.destroy().on(&tx).await;
    check_err("L69", &stale);

    // `frozen?` and `destroyed?` (L72, L73) hold by construction: `delete` consumes the record.
    // `assert s1.destroy` is the destroyed record: the row as it stood.
    let snapshot = s1.clone();
    s1.destroy().on(&tx).await.unwrap();
    check("L71", &snapshot);
    // `assert_predicate s1, :destroyed?`: the row is gone.
    let remaining = LtStringKey::filter(LtStringKey::id.eq(key.clone()))
        .count()
        .on(&tx)
        .await;
    check("L73", &remaining.map(|n| n == 0));
    let found = LtStringKey::find(key).on(&tx).await;
    check_err("L74", &found);
}

#[tokio::test]
async fn locking__test_quote_table_name_reserved_word_references() {
    let cx = Cx::new(&["references"]).await;
    let tx = cx.tx().await;
    let reference = LtReference::find(Id::new(references::MICHAEL_MAGICIAN))
        .on(&tx)
        .await
        .unwrap();
    // `ref.favorite = !ref.favorite`
    let flipped = !reference.favorite.unwrap_or(false);
    let saved = reference
        .change()
        .set(LtReference::favorite, Some(flipped))
        .update()
        .on(&tx)
        .await
        .map(|_| true);
    check("L498", &saved);
}

#[tokio::test]
async fn locking__test_polymorphic_destroy_with_dependencies_and_lock_version() {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    let car = LtCar::new().create().on(&tx).await.unwrap();
    // `assert_difference "car.wheels.count" { car.wheels.create }`: the count after.
    LtWheel::new()
        .set(LtWheel::wheelable, LtWheelWheelable::from(car.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let made = LtWheel::filter(LtWheel::wheelable.eq(LtWheelWheelable::from(car.id)))
        .count()
        .on(&tx)
        .await;
    check("L562/1:assert_equal", &made);

    // `assert_difference "car.wheels.count", -1 { car.reload.destroy }`
    let car = car.reload().on(&tx).await.unwrap();
    let id = car.id;
    car.destroy().on(&tx).await.unwrap();
    let left = LtWheel::filter(LtWheel::wheelable.eq(LtWheelWheelable::from(id)))
        .count()
        .on(&tx)
        .await;
    check("L565/1:assert_equal", &left);
    // `assert_predicate car, :destroyed?` (L568) holds by construction: `delete` consumes the record.
}

/// `counter_test` before the block: `add_column :people, :test_count`, the first person, and
/// the counter and lock it starts with.
async fn counter_setup(tx: &Transaction<'_>) -> LtCountedPerson {
    raw::execute("alter table people add column test_count integer not null default 0")
        .run()
        .on(tx)
        .await
        .unwrap();
    let object = LtCountedPerson::first().on(tx).await.unwrap().unwrap();
    check("L686", &object.test_count);
    check("L687", &object.lock_version);
    object
}

/// `counter_test` after the block: the reloaded counter and lock.
async fn counter_after(tx: &Transaction<'_>, object: LtCountedPerson) {
    let object = object.reload().on(tx).await.unwrap();
    check("L690", &object.test_count);
    check("L691", &object.lock_version);
}

/// `model.increment_counter :test_count, id` (the counters of a table other than `people` are
/// the `custom_lock_version` expansion; the first expansion, `Person`, serves the row).
#[tokio::test]
async fn locking__test_increment_counter_updates_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let object = counter_setup(&tx).await;
    LtCountedPerson::counters([object.id])
        .add(LtCountedPerson::test_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    counter_after(&tx, object).await;
}

/// `model.decrement_counter :test_count, id`.
#[tokio::test]
async fn locking__test_decrement_counter_updates_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let object = counter_setup(&tx).await;
    LtCountedPerson::counters([object.id])
        .add(LtCountedPerson::test_count, -1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    counter_after(&tx, object).await;
}

/// `model.update_counters id, test_count: 1`.
#[tokio::test]
async fn locking__test_update_counters_updates_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let object = counter_setup(&tx).await;
    LtCountedPerson::counters(vec![object.id])
        .add(LtCountedPerson::test_count, 1)
        .update()
        .on(&tx)
        .await
        .unwrap();
    counter_after(&tx, object).await;
}

#[tokio::test]
async fn locking__test_destroy_dependents() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    raw::execute(
        "alter table people add column personal_legacy_things_count integer not null default 0",
    )
    .run()
    .on(&tx)
    .await
    .unwrap();
    let p1 = LtDependentPerson::new()
        .set(LtDependentPerson::first_name, "fjord")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let thing = LtLegacyThing::new()
        .set(LtLegacyThing::person_id, Some(p1.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let p1 = p1.reload().on(&tx).await.unwrap();
    check("L637", &p1.personal_legacy_things_count);
    let (person_id, thing_id) = (p1.id, thing.id);
    // `assert p1.destroy`; `frozen?` (L639) holds by construction, `delete` consumes the record.
    let snapshot = p1.clone();
    p1.destroy().on(&tx).await.unwrap();
    check("L638", &snapshot);
    check_err("L640", &LtDependentPerson::find(person_id).on(&tx).await);
    check_err("L641", &LtLegacyThing::find(thing_id).on(&tx).await);
}

/// `Person.last!`, the row the `PessimisticLockingWhilePreventingWritesTest` rows lock.
async fn last_person(tx: &Transaction<'_>) -> People {
    People::last().on(tx).await.unwrap().unwrap()
}

/// `person.lock!`: the `FOR UPDATE` re-read of that row (what `assert_nothing_raised` returns).
async fn lock_person(tx: &Transaction<'_>, person: &People) -> Result<People> {
    tx.transaction(async |sp| People::query().lock().find(person.id).on(sp).await)
        .await
}

/// `person.with_lock { }`: the same re-read in a transaction, and an empty block (`nil`).
async fn with_lock_person(tx: &Transaction<'_>, person: &People) -> Result<Option<People>> {
    tx.transaction(async |sp| {
        People::query().lock().find(person.id).on(sp).await?;
        Ok(None)
    })
    .await
}

// `ActiveRecord::Base.while_preventing_writes { .. }` is `tx.preventing_writes()`, a guard value
// over the executor (D2154): a lock read through it is `Error::ReadOnly`, on SQLite too, where the
// lock writes no SQL. The nested `while_preventing_writes(false)` rows are the plain rows.

/// `person.lock!` (or `lock!(CUSTOM_LOCK)`) through the guard; `share` is the custom lock.
async fn lock_guarded(tx: &Transaction<'_>, person: &People, share: bool) -> Result<People> {
    let guard = tx.preventing_writes();
    if share {
        People::query().for_share().find(person.id).on(&guard).await
    } else {
        People::query().lock().find(person.id).on(&guard).await
    }
}

#[tokio::test]
async fn locking__test_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    check_err("L879", &lock_guarded(&tx, &person, false).await);
}

#[tokio::test]
async fn locking__test_custom_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    check_err("L899", &lock_guarded(&tx, &person, true).await);
}

#[tokio::test]
async fn locking__test_with_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    // `person.with_lock { }`: the transaction's re-read is the refused lock.
    let result = tx
        .transaction(async |sp| {
            People::query()
                .lock()
                .find(person.id)
                .on(&sp.preventing_writes())
                .await
                .map(|_| ())
        })
        .await;
    check_err("L916", &result);
}

#[tokio::test]
async fn locking__test_custom_with_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    let result = tx
        .transaction(async |sp| {
            People::query()
                .for_share()
                .find(person.id)
                .on(&sp.preventing_writes())
                .await
                .map(|_| ())
        })
        .await;
    check_err("L938", &result);
}

#[tokio::test]
async fn locking__test_relation_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Person.lock.find_by id: 1`
    let found = People::query()
        .filter(People::id.eq(Id::new(1)))
        .lock()
        .first()
        .on(&tx.preventing_writes())
        .await;
    check_err("L953", &found);
}

#[tokio::test]
async fn locking__test_custom_relation_lock_when_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = People::query()
        .filter(People::id.eq(Id::new(1)))
        .for_share()
        .first()
        .on(&tx.preventing_writes())
        .await;
    check_err("L971", &found);
}

#[tokio::test]
async fn locking__test_lock_when_not_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    check("L871", &lock_person(&tx, &person).await);
}

#[tokio::test]
async fn locking__test_lock_when_not_preventing_writes_nested() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    // `while_preventing_writes { while_preventing_writes(false) { person.lock! } }`
    let locked = lock_person(&tx, &person).await;
    check("L889", &locked);
}

#[tokio::test]
async fn locking__test_with_lock_when_not_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    check("L907", &with_lock_person(&tx, &person).await);
}

#[tokio::test]
async fn locking__test_with_lock_when_not_preventing_writes_nested() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = last_person(&tx).await;
    let nested = with_lock_person(&tx, &person).await;
    check("L927", &nested);
}

#[tokio::test]
async fn locking__test_relation_lock_when_not_preventing_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Person.lock.find_by id: 1`
    let found = People::query()
        .filter(People::id.eq(Id::new(1)))
        .lock()
        .first()
        .on(&tx)
        .await;
    check("L946", &found);
}

#[tokio::test]
async fn locking__test_relation_lock_when_not_preventing_writes_nested() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = People::filter(People::id.eq(Id::new(1)))
        .lock()
        .first()
        .on(&tx)
        .await;
    check("L962", &found);
}

// PostgreSQL only: SQLite has no `FOR UPDATE` and Rails skips both.

#[tokio::test]
async fn locking__test_with_lock_configures_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = People::find(Id::new(1)).on(&tx).await.unwrap();
    let inner: Result<(bool, bool), Error> = tx
        .transaction(async |outer| {
            // `Person.transaction { current_transaction.joinable? }`.
            check("L783", &outer.is_joinable());
            outer
                .with_lock(
                    &person,
                    TxOptions::new().joinable(false),
                    async |inner, _locked| {
                        let own = inner.savepoint_name() != outer.savepoint_name();
                        Ok((own, inner.is_joinable()))
                    },
                )
                .await
        })
        .await;
    let (own, joinable) = inner.unwrap();
    // `refute_equal outer_transaction, current_transaction`: the block has a savepoint of its own.
    check_held("L786", &["refute_equal"], own);
    check("L787", &joinable);
}

#[tokio::test]
async fn locking__test_lock_sending_custom_lock_statement() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `person.lock!("FOR SHARE NOWAIT")`
    let (locked, sql) = capture(tx.transaction(async |sp| {
        People::query()
            .for_share()
            .nowait()
            .find(Id::new(1))
            .on(sp)
            .await
    }))
    .await;
    locked.unwrap();
    // Rails' window also holds the fixture load, so its statements are volatile; what the
    // assertion says is that one statement matches `/LIMIT \$?\d FOR SHARE NOWAIT/`.
    check_match(
        "L796",
        &sql.statements.join("\n"),
        r"LIMIT \$?\d+ FOR SHARE NOWAIT",
    );
}

#[tokio::test]
async fn locking__test_with_lock_locks_with_no_args() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = People::find(Id::new(1)).on(&tx).await.unwrap();
    let (locked, sql) = capture(with_lock_person(&tx, &person)).await;
    locked.unwrap();
    check_match(
        "L812",
        &sql.statements.join("\n"),
        r"(?i)LIMIT \$?\d+ FOR UPDATE",
    );
}

/// `Frog`'s `after_save { with_lock { } }`: `Callbacks::after_write_in` hands the hook a
/// `Lockable` executor, so it re-reads the stored row `FOR UPDATE` (`assert_nothing_raised`).
#[tokio::test]
async fn locking__test_locking_in_after_save_callback() {
    use loco_orm_conformance::ar::be::BeFrog;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let frog = BeFrog::new()
        .set(BeFrog::name, Some("Old Frog".into()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let saved = frog
        .change()
        .set(BeFrog::name, Some("New Frog".into()))
        .update()
        .on(&tx)
        .await;
    // `assert_nothing_raised`: neither save raised.
    check("L750", &saved.is_ok());
}

/// PostgreSQL only (Rails skips an in-memory database): one transaction reads a row and waits
/// while a second reads it without a lock; the second finishes first, and the waits are timed
/// on the clock (`std::time::Instant`) with the same four orderings Rails asserts.
#[tokio::test]
async fn locking__test_no_locks_no_wait() {
    if rails_skipped() {
        return;
    }
    // SQLite: a file database with two connections, and deferred transactions (Rails' default;
    // loco-orm's are `BEGIN IMMEDIATE`), so the two overlap.
    let cx = Cx::isolated_file(FIXTURES).await;
    let db = cx.db();
    let a_wakeup = tokio::sync::Notify::new();
    let b_wakeup = tokio::sync::Notify::new();
    let a = async {
        let t0 = std::time::Instant::now();
        db.transaction_with(
            loco_orm::TxOptions::new().deferred(),
            async |tx| -> Result<()> {
                People::find(Id::new(1)).on(tx).await?;
                b_wakeup.notify_one();
                a_wakeup.notified().await;
                Ok(())
            },
        )
        .await
        .unwrap();
        (t0, std::time::Instant::now())
    };
    let b = async {
        b_wakeup.notified().await;
        let t2 = std::time::Instant::now();
        db.transaction_with(
            loco_orm::TxOptions::new().deferred(),
            async |tx| -> Result<()> {
                People::find(Id::new(1)).on(tx).await?;
                Ok(())
            },
        )
        .await
        .unwrap();
        a_wakeup.notify_one();
        (t2, std::time::Instant::now())
    };
    let ((t0, t1), (t2, t3)) = tokio::join!(a, b);
    check("L852", &(t1 > t0));
    check("L853", &(t2 > t0));
    check("L854", &(t3 > t2));
    check("L821", &(t1 > t3));
}

/// `Wheel`'s `belongs_to :wheelable, polymorphic: true, counter_cache: true, touch:
/// :wheels_owned_at` keeps the car's `wheels_count`, lock and a named touch column in step:
/// a relation with `touch` and `counter_cache` sends ONE `UPDATE` for counter, stamps and lock
/// (`counter-touch-merge`, D262); an update that moves no counter touches alone.
#[tokio::test]
async fn locking__test_counter_cache_with_touch_and_lock_version() {
    let cx = Cx::travelling(&["cars"]).await;
    let tx = cx.tx().await;
    let car = LtCtCar::new().create().on(&tx).await.unwrap();
    check("L516", &car.wheels_count);
    check("L517", &car.lock_version);

    // The `assert_operator` rows compare instants Rails read from its clock (volatile in the
    // trace): `check_instants` holds them to Rails' relation (each stamp is later than the earlier
    // one) and reverses it under `ORACLE_PERTURB`.
    let (updated, owned) = (car.updated_at, car.wheels_owned_at);
    cx.travel(chrono::Duration::seconds(1));
    let (car, sql) = Box::pin(capture(async {
        LtCtWheel::new()
            .set(LtCtWheel::wheelable, Some(LtCtWheelable::from(car.id)))
            .create()
            .on(&tx)
            .await?;
        car.reload().on(&tx).await
    }))
    .await;
    let car = car.unwrap();
    check_sql("L525", &sql);
    check("L525", &car.wheels_count);
    check("L526", &car.lock_version);
    check_instants("L527", Instants::Before, updated, car.updated_at);
    check_instants(
        "L528",
        Instants::Before,
        owned.unwrap(),
        car.wheels_owned_at.unwrap(),
    );

    // `car.wheels.first.update(size: 42)`: the key does not move, so the touch runs alone.
    let (updated, owned) = (car.updated_at, car.wheels_owned_at);
    cx.travel(chrono::Duration::seconds(2));
    let (car, sql) = Box::pin(capture(async {
        let wheel = car
            .assoc(LtCtCar::wheels)
            .load()
            .on(&tx)
            .await?
            .into_vec()
            .remove(0);
        wheel
            .change()
            .set(LtCtWheel::size, Some(42))
            .update()
            .on(&tx)
            .await?;
        car.reload().on(&tx).await
    }))
    .await;
    let car = car.unwrap();
    check_sql("L536", &sql);
    check("L536", &car.wheels_count);
    check("L537", &car.lock_version);
    check_instants("L538", Instants::Before, updated, car.updated_at);
    check_instants(
        "L539",
        Instants::Before,
        owned.unwrap(),
        car.wheels_owned_at.unwrap(),
    );

    // `car.wheels.first.destroy!`: counter, stamps and lock in one `UPDATE`.
    let (updated, owned) = (car.updated_at, car.wheels_owned_at);
    cx.travel(chrono::Duration::seconds(3));
    let (car, sql) = Box::pin(capture(async {
        let wheel = car
            .assoc(LtCtCar::wheels)
            .load()
            .on(&tx)
            .await?
            .into_vec()
            .remove(0);
        wheel.destroy().on(&tx).await?;
        car.reload().on(&tx).await
    }))
    .await;
    let car = car.unwrap();
    check_sql("L547", &sql);
    check("L547", &car.wheels_count);
    check("L548", &car.lock_version);
    check_instants("L549", Instants::Before, updated, car.updated_at);
    check_instants(
        "L550",
        Instants::Before,
        owned.unwrap(),
        car.wheels_owned_at.unwrap(),
    );

    // `car.wheels << Wheel.create!`: the key changes from NULL, so a counter moves.
    let spare = LtCtWheel::new().create().on(&tx).await.unwrap();
    let (car, sql) = Box::pin(capture(async {
        car.assoc(LtCtCar::wheels).push(&spare).on(&tx).await?;
        car.reload().on(&tx).await
    }))
    .await;
    let car = car.unwrap();
    check_sql("L553", &sql);
    check("L553", &car.wheels_count);
    check("L554", &car.lock_version);
    // `assert_nothing_raised { car.update(name: "herbie") }`: the lock the car holds is current.
    car.change()
        .set(LtCtCar::name, Some("herbie".into()))
        .update()
        .on(&tx)
        .await
        .unwrap();
}

/// `person.with_lock(isolation: :read_uncommitted) { .. }`: `Db::with_lock` begins the
/// transaction at that level and re-reads the row `FOR UPDATE` inside it.
#[tokio::test]
async fn locking__test_with_lock_sets_isolation() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(FIXTURES).await;
    let person = People::find(Id::new(1)).on(cx.db()).await.unwrap();
    cx.db()
        .with_lock(
            &person,
            loco_orm::TxOptions::new().isolation(loco_orm::Isolation::ReadUncommitted),
            async |tx, _locked| {
                check("L806", &tx.isolation());
                Ok::<_, Error>(())
            },
        )
        .await
        .unwrap();
}
