//! Unit DY (D240): the dirty-tracking rows of `locking_test.rb`, `primary_keys_test.rb` and
//! `timestamp_test.rb`, and the timestamps index.
//!
//! A record is a stored row; what Rails writes as `person.id = 42` is `person.change().rekey(42)`,
//! and `person.touch; person.changed?` reads the changeset the touch did not write.

use loco_orm::raw;
use loco_orm_conformance::ar::dy::{DyDeveloper, DyPerson};
use loco_orm_conformance::ar::LockedWithoutDefault;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::mig::Mig;
use loco_orm_conformance::models::{CpkBook, Topic};
use loco_orm_conformance::oracle::{check_instants, Instants};
use loco_orm_conformance::prelude::*;

/// `fixtures :people`.
const PEOPLE: &[&str] = &["people"];

/// `cpk_books(:cpk_great_author_first_book)`'s `(author_id, id)`.
const FIRST_BOOK: (i32, i32) = (550_090_038, 342_015_473);

#[tokio::test]
async fn locking__test_update_with_dirty_primary_key() {
    let cx = Cx::new(PEOPLE).await;
    let tx = cx.tx().await;
    // `person.id = 2; person.save!` is a primary-key violation (a savepoint keeps PostgreSQL's
    // transaction usable, as the fixture transaction is in Rails).
    let person = DyPerson::find(Id::new(1)).on(&tx).await.unwrap();
    let clash = tx
        .transaction(async |sp| person.change().rekey(Id::new(2)).update().on(sp).await)
        .await;
    check_err("L203", &clash);
    // `person.id = 42; person.save!` moves the row.
    let person = DyPerson::find(Id::new(1)).on(&tx).await.unwrap();
    person
        .change()
        .rekey(Id::new(42))
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L213", &DyPerson::find(Id::new(42)).on(&tx).await);
    check_err("L214", &DyPerson::find(Id::new(1)).on(&tx).await);
}

#[tokio::test]
async fn locking__test_delete_with_dirty_primary_key() {
    let cx = Cx::new(PEOPLE).await;
    let tx = cx.tx().await;
    // `person.id = 2` is an assignment on a changeset, which nothing writes and `delete` never
    // reads: the record is the stored row, so `delete` removes row 1 and row 2 stays.
    let person = DyPerson::find(Id::new(1)).on(&tx).await.unwrap();
    #[allow(unused_variables)]
    let assigned = person.clone().change().rekey(Id::new(2));
    person.destroy().on(&tx).await.unwrap();
    // The assignment was never written: row 2 is the stored row 2 (David, lock 0), not a moved row 1.
    check("L224", &DyPerson::find(Id::new(2)).on(&tx).await);
    check_err("L225", &DyPerson::find(Id::new(1)).on(&tx).await);
}

#[tokio::test]
async fn locking__test_destroy_with_dirty_primary_key() {
    let cx = Cx::new(PEOPLE).await;
    let tx = cx.tx().await;
    let person = DyPerson::find(Id::new(1)).on(&tx).await.unwrap();
    #[allow(unused_variables)]
    let assigned = person.clone().change().rekey(Id::new(2));
    // `destroy` and `delete` are one verb here: the model has no callbacks to run.
    person.destroy().on(&tx).await.unwrap();
    check("L235", &DyPerson::find(Id::new(2)).on(&tx).await);
    check_err("L236", &DyPerson::find(Id::new(1)).on(&tx).await);
}

#[tokio::test]
async fn locking__test_touch_existing_lock_without_default_should_work_with_null_in_the_database() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO lock_without_defaults(title) VALUES('title1')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let t1 = LockedWithoutDefault::last().on(&tx).await.unwrap().unwrap();
    // A NULL lock column reads as 0 in Rails (`lock_version`) and as NULL before the type cast.
    check("L297", &t1.lock_version.unwrap_or_default());
    check("L298", &t1.lock_version);
    let touched = t1.touch_saved().on(&tx).await.unwrap();
    check("L302", &touched.lock_version);
    check("L304", &touched.has_saved_changes());
    let mut keys: Vec<&str> = touched
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    check("L305", &keys);
    // `refute_predicate t1, :changed?`: a touch writes nothing but its stamps.
    check(
        "L303",
        &!touched.into_record().change().has_changes_to_save(),
    );
}

#[tokio::test]
async fn primary_keys__test_id_was() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let topic = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    check("L72", &topic.id);
    let change = topic.change().rekey(Id::new(3));
    check("L76", &change.attribute_was(Topic::id));
    check("L77", &change.attribute(Topic::id));
}

#[tokio::test]
async fn primary_keys__test_id_was_composite() {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    let book = CpkBook::find(FIRST_BOOK).on(&tx).await.unwrap();
    check("L447", &vec![book.author_id, book.id]);
    let change = book.change().rekey((42, 42));
    let was = vec![
        change.attribute_was(CpkBook::author_id),
        change.attribute_was(CpkBook::id),
    ];
    check("L451", &was);
    let now = vec![
        change.attribute(CpkBook::author_id),
        change.attribute(CpkBook::id),
    ];
    check("L452", &now);
}

#[tokio::test]
async fn timestamp__test_touching_a_record_updates_its_timestamp() {
    let cx = Cx::at(
        &["developers"],
        loco_orm::Timestamp::from_timestamp(1_800_000_000, 0).unwrap_or_default(),
    )
    .await;
    let tx = cx.tx().await;
    // `@developer = Developer.first`: its stamps are the fixture's, older than the clock.
    let developer = DyDeveloper::first().on(&tx).await.unwrap().unwrap();
    let previously_updated_at = developer.legacy_updated_at.unwrap_or_default();
    let previous_salary = developer.salary.unwrap_or_default();
    // `@developer.salary = previous_salary + 10000; @developer.touch`.
    let pending = developer
        .clone()
        .change()
        .set(DyDeveloper::salary, Some(previous_salary + 10_000));
    // `touch` writes the stamps and leaves the assigned salary pending.
    let touched = pending.touch_saved().on(&tx).await.unwrap();
    check_instants(
        "L43",
        Instants::NotEqual,
        previously_updated_at,
        touched.legacy_updated_at.unwrap_or_default(),
    );
    check("L44", &pending.attribute(DyDeveloper::salary));
    check("L45", &pending.will_save_change_to(DyDeveloper::salary));
    check("L46", &pending.has_changes_to_save());
    let changed: Vec<&str> = pending
        .changed()
        .iter()
        .map(loco_orm::ColumnRef::name)
        .collect();
    check("L47", &changed);
    check("L48", &touched.has_saved_changes());
    let mut keys: Vec<&str> = touched
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    check("L49", &keys);
    let reloaded = touched.into_record().reload().on(&tx).await.unwrap();
    check("L52", &reloaded.salary);
}

#[tokio::test]
async fn timestamp__test_index_is_created_for_both_timestamps() {
    let mut m = Mig::new().await;
    m.apply(|s| {
        s.create_table("foos", |t| {
            t.timestamps().null().index();
        });
    })
    .await
    .unwrap_or_else(|e| panic!("setup: {e}"));
    let mut columns: Vec<String> = m
        .catalog()
        .indexes("foos")
        .await
        .into_iter()
        .flat_map(|i| i.columns)
        .collect();
    columns.sort();
    check("L660", &columns);
}

#[tokio::test]
async fn locking__test_lock_column_is_mass_assignable() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Person.new(p1.attributes)` (unit XP, D3507, coordinator ruling): the lock column is set
    // through the typed builder like any other attribute; it is not protected.
    let copy = |p: &DyPerson| {
        DyPerson::new()
            .set(DyPerson::first_name, p.first_name.clone())
            .set(DyPerson::lock_version, p.lock_version)
    };
    let p1 = DyPerson::new()
        .set(DyPerson::first_name, "bianca")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L271", &p1.lock_version);
    let fresh = copy(&p1).new_record(&tx).await.unwrap();
    check("L272", &fresh.get(DyPerson::lock_version));
    let p1 = p1
        .change()
        .set(DyPerson::first_name, "bianca2")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L276", &p1.lock_version);
    let fresh = copy(&p1).new_record(&tx).await.unwrap();
    check("L277", &fresh.get(DyPerson::lock_version));
}
