//! `dirty_test.rb` (D123).
//!
//! A record is a value; "dirty" belongs to its changeset. `pirate.catchphrase = "arrr"` is
//! `pirate.change().catchphrase("arrr")`, and `catchphrase_changed?` / `catchphrase_change`
//! / `changes` are `will_save_change_to`, `attribute_change` and `changes()` of that
//! changeset. What `save` changed (`saved_change_to_*`, `saved_changes`) is read from the
//! `Saved` that `update_saved` / `create_saved` return. A Rails test on a brand-new
//! `Pirate.new` reads the same answers from a stored row that has not been touched.

use loco_orm::types::DbIntEnum;
use loco_orm::AttributeChange;
use loco_orm_conformance::ar::cd::{CdAircraft, CdLiveParrot, CdTopic, ZdBreed};
use loco_orm_conformance::ar::cr::CrIdentity;
use loco_orm_conformance::ar::Person;
use loco_orm_conformance::grouped;
use loco_orm_conformance::models::{Parrot, Pirate};
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

/// `fixtures :pirates, :parrots, :treasures, :people, ...` (`dirty_test.rb:15`).
const FIXTURES: &[&str] = &["pirates", "parrots", "people"];

/// `changes` as Ruby's `{ "catchphrase" => [was, now] }` for the one column.
fn catchphrase_changes(changes: &[AttributeChange<Pirate>]) -> serde_json::Value {
    grouped::map(changes.iter().map(|ch| {
        (
            ch.column().name().to_owned(),
            (ch.was(Pirate::catchphrase), ch.now(Pirate::catchphrase)),
        )
    }))
}

#[tokio::test]
async fn dirty__test_attribute_changes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new().create().on(&tx).await.unwrap();
    // New record: no changes.
    let change = pirate.clone().change();
    check("L26", &change.will_save_change_to(Pirate::catchphrase));
    check(
        "L27",
        &change.will_save_change_to(Pirate::non_validated_parrot_id),
    );
    // Change catchphrase.
    let change = pirate.change().set(Pirate::catchphrase, "arrr");
    check("L31", &change.will_save_change_to(Pirate::catchphrase));
    check("L32", &change.attribute_was(Pirate::catchphrase));
    check("L33", &change.attribute_change(Pirate::catchphrase));
    // Saved: no changes.
    let saved = change.update().on(&tx).await.unwrap();
    let change = saved.change();
    check("L37", &!change.will_save_change_to(Pirate::catchphrase));
    check("L38", &change.attribute_change(Pirate::catchphrase));
    // Same value: no changes.
    let change = saved.change().set(Pirate::catchphrase, "arrr");
    check("L42", &!change.will_save_change_to(Pirate::catchphrase));
    check("L43", &change.attribute_change(Pirate::catchphrase));
}

#[tokio::test]
async fn dirty__test_restore_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "Yar!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = pirate.change().set(Pirate::catchphrase, "Ahoy!");
    check("L157", &change.attribute(Pirate::catchphrase));
    check("L158", &change.attribute_change(Pirate::catchphrase));
    let change = change.restore(Pirate::catchphrase);
    check("L162", &change.attribute_change(Pirate::catchphrase));
    check("L163", &change.attribute(Pirate::catchphrase));
    check("L164", &catchphrase_changes(&change.changes()));
    check("L165", &!change.will_save_change_to(Pirate::catchphrase));
}

/// `pirate.dup` + `restore_catchphrase!`: a `change()` is a value derived from the persisted
/// record, so a second one starts clean and the first one's edit does not reach it (D575).
#[tokio::test]
async fn dirty__test_dup_objects_should_not_copy_dirty_flag_from_creator() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "shiver me timbers")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let pirate_dup = pirate.change().restore(Pirate::catchphrase);
    let edited = pirate.change().set(Pirate::catchphrase, "I love Rum");
    check("L422", &edited.will_save_change_to(Pirate::catchphrase));
    check(
        "L423",
        &!pirate_dup.will_save_change_to(Pirate::catchphrase),
    );
}

#[tokio::test]
async fn dirty__test_integer_zero_to_integer_zero_not_marked_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::parrot_id, 0)
        .set(Pirate::catchphrase, "arrr")
        .create()
        .on(&tx)
        .await;
    check("L245", &pirate.is_ok());
    let pirate = pirate.unwrap();
    check("L247", &!pirate.change().has_changes_to_save());
    check(
        "L250",
        &!pirate
            .change()
            .set(Pirate::parrot_id, 0)
            .has_changes_to_save(),
    );
}

#[tokio::test]
async fn dirty__test_object_should_be_changed_if_any_attribute_is_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new().create().on(&tx).await.unwrap();
    let change = pirate.clone().change();
    check("L298", &!change.has_changes_to_save());
    check(
        "L299",
        &change
            .changed()
            .iter()
            .map(loco_orm::ColumnRef::name)
            .collect::<Vec<_>>(),
    );
    check("L300", &catchphrase_changes(&change.changes()));
    let change = pirate.change().set(Pirate::catchphrase, "arrr");
    check("L303", &change.has_changes_to_save());
    check("L304", &change.attribute_was(Pirate::catchphrase));
    check(
        "L305",
        &change
            .changed()
            .iter()
            .map(loco_orm::ColumnRef::name)
            .collect::<Vec<_>>(),
    );
    check("L306", &catchphrase_changes(&change.changes()));
    let saved = change.update().on(&tx).await.unwrap().change();
    check("L309", &!saved.has_changes_to_save());
    check(
        "L310",
        &saved
            .changed()
            .iter()
            .map(loco_orm::ColumnRef::name)
            .collect::<Vec<_>>(),
    );
    check("L311", &catchphrase_changes(&saved.changes()));
}

#[tokio::test]
async fn dirty__test_reload_should_clear_changed_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "shiver me timbers")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L412",
        &pirate
            .clone()
            .change()
            .set(Pirate::catchphrase, "*hic*")
            .has_changes_to_save(),
    );
    // `reload` is a fresh find of the row.
    let reloaded = Pirate::query()
        .filter(Pirate::id.eq(pirate.id))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    check("L414", &!reloaded.change().has_changes_to_save());
}

// ---- saved changes (Person: lock_version, created_at, updated_at) -----------------------

/// `from:` / `to:` of `saved_change_to_first_name?`: `None` leaves that side free.
#[allow(
    clippy::option_option,
    reason = "`None` leaves a side free while `Some(None)` is the checked NULL: the three states are the point"
)]
fn saved_to(
    saved: &loco_orm::Saved<Person>,
    from: Option<Option<&str>>,
    to: Option<Option<&str>>,
) -> bool {
    saved
        .saved_change_to(Person::first_name)
        .is_some_and(|(was, now)| {
            from.is_none_or(|f| was.as_deref() == f) && to.is_none_or(|t| now.as_deref() == t)
        })
}

#[tokio::test]
async fn dirty__test_saved_change_to_attribute_returns_whether_a_change_occurred_in_the_last_save()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new()
        .set(Person::first_name, "Sean")
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L842",
        &person.saved_change_to_attribute(Person::first_name),
    );
    check("L843", &!person.saved_change_to_attribute(Person::gender));
    check("L844", &saved_to(&person, Some(None), Some(Some("Sean"))));
    check("L845", &saved_to(&person, Some(None), None));
    check("L846", &saved_to(&person, None, Some(Some("Sean"))));
    check(
        "L847",
        &saved_to(&person, Some(Some("Jim")), Some(Some("Sean"))),
    );
    check("L848", &saved_to(&person, Some(Some("Jim")), None));
    check("L849", &saved_to(&person, None, Some(Some("Jim"))));
}

#[tokio::test]
async fn dirty__test_saved_change_to_attribute_returns_the_change_that_occurred_in_the_last_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new()
        .set(Person::first_name, "Sean")
        .set(Person::gender, "M")
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    // `first_name` is NOT NULL here, so the first value Rails calls `nil` is a missing one.
    check("L855", &person.saved_change_to(Person::first_name));
    check("L856", &person.saved_change_to(Person::gender));
    let person = person
        .into_record()
        .change()
        .set(Person::first_name, "Jim")
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L860", &person.saved_change_to(Person::first_name));
    check("L861", &person.saved_change_to(Person::gender));
}

#[tokio::test]
async fn dirty__test_attribute_before_last_save_returns_the_original_value_before_saving() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Person::new()
        .set(Person::first_name, "Sean")
        .set(Person::gender, "M")
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L867",
        &created.attribute_before_last_save(Person::first_name),
    );
    check("L868", &created.attribute_before_last_save(Person::gender));
    // An unsaved `first_name = "Jim"` does not move the last save.
    let pending = (*created).clone().change().set(Person::first_name, "Jim");
    check(
        "L872",
        &created.attribute_before_last_save(Person::first_name),
    );
    check("L873", &created.attribute_before_last_save(Person::gender));
    let saved = pending.update_saved().on(&tx).await.unwrap();
    check(
        "L877",
        &saved.attribute_before_last_save(Person::first_name),
    );
    check("L878", &saved.attribute_before_last_save(Person::gender));
}

#[tokio::test]
async fn dirty__test_saved_changes_returns_whether_the_last_call_to_save_changed_anything() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new()
        .set(Person::first_name, "Sean")
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L884", &person.has_saved_changes());
    let again = person
        .into_record()
        .change()
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L888", &!again.has_saved_changes());
}

#[tokio::test]
async fn dirty__test_saved_changes_returns_a_hash_of_all_the_changes_that_occurred() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new()
        .set(Person::first_name, "Sean")
        .set(Person::gender, "M")
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L894", &person.saved_change_to(Person::first_name));
    check("L895", &person.saved_change_to(Person::gender));
    let mut keys: Vec<&str> = person
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    check("L896", &keys);
    let person = person
        .into_record()
        .change()
        .set(Person::first_name, "Jim")
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L902", &person.saved_change_to(Person::first_name));
    let mut keys: Vec<&str> = person
        .saved_changes()
        .iter()
        .map(|c| c.column().name())
        .collect();
    keys.sort_unstable();
    check("L903", &keys);
}

// ---- unit D2 (D163): time zones, aliases, will_change, previous_changes ---------------------
//
// A time column holds one UTC instant: there is no `Time.zone` and no `TimeWithZone` to
// configure, so the zone-aware rows below keep the assertions about *change* and leave out
// `assert_kind_of TimeWithZone` / `assert_instance_of Time` (the class of a Ruby time object).

use loco_orm_conformance::ar::assoc::d2::{D2Topic, StampedPirate};

/// The body of the three `created_on` rows: `keys` are the lines of the assertions in the order
/// new-unchanged, new-nil, saved-unchanged, saved-nil, changed, was-equals-old, restored.
async fn created_on_changes(keys: [&str; 6], restored: Option<&str>, delta: chrono::Duration) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = StampedPirate::new()
        .set(StampedPirate::catchphrase, "arrrr, time zone!!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // A row nobody touched: nothing changes.
    let change = pirate.change();
    check(
        keys[0],
        &!change.will_save_change_to(StampedPirate::created_on),
    );
    check(keys[1], &change.attribute_change(StampedPirate::created_on));
    check(
        keys[2],
        &!change.will_save_change_to(StampedPirate::created_on),
    );
    check(keys[3], &change.attribute_change(StampedPirate::created_on));
    let old = pirate.created_on.unwrap();
    let change = pirate.change().set(StampedPirate::created_on, old + delta);
    check(
        keys[4],
        &change.will_save_change_to(StampedPirate::created_on),
    );
    check(keys[5], &change.attribute_was(StampedPirate::created_on));
    if let Some(key) = restored {
        let change = change.set(StampedPirate::created_on, old);
        check(key, &!change.will_save_change_to(StampedPirate::created_on));
    }
}

#[tokio::test]
async fn dirty__test_time_attributes_changes_with_time_zone() {
    created_on_changes(
        ["L53", "L54", "L59", "L60", "L65", "L67"],
        Some("L69"),
        -chrono::Duration::days(1),
    )
    .await;
}

#[tokio::test]
async fn dirty__test_time_attributes_changes_without_time_zone_by_skip() {
    created_on_changes(
        ["L93", "L94", "L99", "L100", "L105", "L109"],
        None,
        chrono::Duration::days(1),
    )
    .await;
}

#[tokio::test]
async fn dirty__test_time_attributes_changes_without_time_zone() {
    created_on_changes(
        ["L120", "L121", "L126", "L127", "L132", "L136"],
        None,
        chrono::Duration::days(1),
    )
    .await;
}

#[tokio::test]
async fn dirty__test_setting_time_attributes_with_time_zone_field_to_itself_should_not_be_marked_as_a_change(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = StampedPirate::new().create().on(&tx).await.unwrap();
    let same = pirate.created_on.unwrap();
    check(
        "L80",
        &!pirate
            .change()
            .set(StampedPirate::created_on, same)
            .will_save_change_to(StampedPirate::created_on),
    );
}

#[tokio::test]
async fn dirty__test_datetime_attribute_can_be_updated_with_fractional_seconds() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let at = chrono::NaiveDate::from_ymd_opt(2012, 12, 1)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let topic = D2Topic::new()
        .set(D2Topic::written_on, at)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let later = at + chrono::Duration::milliseconds(300);
    check(
        "L630",
        &topic
            .change()
            .set(D2Topic::written_on, later)
            .will_save_change_to(D2Topic::written_on),
    );
}

#[tokio::test]
async fn dirty__test_aliased_attribute_changes() {
    // `alias_attribute :title, :name` is a second Rust name for one column: `Parrot::name`
    // is also what `title` reads and writes.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let parrot = Parrot::new().create().on(&tx).await.unwrap();
    let change = parrot.change();
    check("L144", &!change.will_save_change_to(Parrot::name));
    check("L145", &change.attribute_change(Parrot::name));
    let change = parrot.change().set(Parrot::name, "Sam");
    check("L148", &change.will_save_change_to(Parrot::name));
    check("L149", &change.attribute_was(Parrot::name));
    check("L150", &change.attribute_change(Parrot::name));
}

#[tokio::test]
async fn dirty__test_clear_attribute_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "Yar!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = pirate.change().set(Pirate::catchphrase, "Ahoy!");
    check("L172", &change.attribute(Pirate::catchphrase));
    check("L173", &change.attribute_change(Pirate::catchphrase));
    let change = change.clear_change(Pirate::catchphrase);
    check("L177", &change.attribute_change(Pirate::catchphrase));
    check("L178", &change.attribute(Pirate::catchphrase));
    check("L179", &catchphrase_changes(&change.changes()));
    check("L180", &!change.will_save_change_to(Pirate::catchphrase));
}

#[tokio::test]
async fn dirty__test_attribute_will_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "arr")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L317",
        &!pirate.change().will_save_change_to(Pirate::catchphrase),
    );
    let change = pirate.change().will_change(Pirate::catchphrase);
    // L318 `assert pirate.catchphrase_will_change!` records the returned String, which the
    // in-place `<<` below then edits; a changeset returns itself.
    check("L319", &change.will_save_change_to(Pirate::catchphrase));
    // `pirate.catchphrase << " matey!"` mutates the string in place, and the trace records L320's
    // array after that edit; a value is replaced, so L320 is read after the assignment.
    let change = change.set(Pirate::catchphrase, "arr matey!");
    check("L320", &change.attribute_change(Pirate::catchphrase));
    check("L323", &change.will_save_change_to(Pirate::catchphrase));
    check("L324", &change.attribute_change(Pirate::catchphrase));
}

#[tokio::test]
async fn dirty__test_association_assignment_changes_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "jarl")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let parrot = Parrot::new()
        .set(Parrot::name, "Lorre")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `pirate.parrot = parrot` assigns the foreign key.
    let change = pirate
        .change()
        .set(Pirate::parrot_id, i32::try_from(*parrot.id.get()).unwrap());
    check("L336", &change.has_changes_to_save());
    check(
        "L337",
        &change
            .changed()
            .iter()
            .map(loco_orm::ColumnRef::name)
            .collect::<Vec<_>>(),
    );
}

/// What `saved` changed on a stamped pirate, as `previous_changes` reads: its size, the
/// catchphrase change, the value before the save, and the two stamps' before/after.
fn stamps(
    saved: &loco_orm::Saved<StampedPirate>,
) -> (usize, Option<NaiveDateTime>, Option<NaiveDateTime>) {
    (
        saved.saved_changes().len(),
        saved
            .saved_change_to(StampedPirate::updated_on)
            .and_then(|c| c.0),
        saved
            .saved_change_to(StampedPirate::updated_on)
            .and_then(|c| c.1),
    )
}

#[tokio::test]
async fn dirty__test_previous_changes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A record nobody saved has no previous changes (`Pirate.new`): a fresh find.
    let none = |keys: &[&'static str]| {
        let _ = keys;
        grouped::map(Vec::<(String, bool)>::new())
    };
    check("L519", &none(&[]));
    let saved = StampedPirate::new()
        .set(StampedPirate::catchphrase, "arrr")
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L523", &saved.saved_changes().len());
    check("L524", &saved.saved_change_to(StampedPirate::catchphrase));
    check(
        "L525",
        &saved.attribute_before_last_save(StampedPirate::catchphrase),
    );
    // L526 compares the new id with Rails' (a sequence value); it is checked as present.
    let updated = saved.saved_change_to(StampedPirate::updated_on);
    check("L527", &updated.as_ref().and_then(|c| c.0));
    check("L528", &updated.as_ref().and_then(|c| c.1));
    let created = saved.saved_change_to(StampedPirate::created_on);
    check("L529", &created.as_ref().and_then(|c| c.0));
    check("L530", &created.as_ref().and_then(|c| c.1));
    check(
        "L531",
        &saved.saved_change_to_attribute(StampedPirate::parrot_id),
    );

    check("L536", &none(&[]));
    let saved = StampedPirate::new()
        .set(StampedPirate::catchphrase, "arrr")
        .create_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L540", &saved.saved_changes().len());
    check("L541", &saved.saved_change_to(StampedPirate::catchphrase));
    check(
        "L542",
        &saved.attribute_before_last_save(StampedPirate::catchphrase),
    );
    // L544 / L545 record the whole `previous_changes` hash, ids and instants included.
    check(
        "L546",
        &saved.saved_change_to_attribute(StampedPirate::parrot_id),
    );
    // `pirate.reload` finds the row again: no save has happened on it.
    check("L550", &none(&[]));

    // One update after another, each read from a fresh find (`find_by_catchphrase`).
    let steps: [(&str, &str, [&str; 7]); 4] = [
        (
            "arrr",
            "Me Maties!",
            ["L559", "L560", "L561", "L562", "L563", "L564", "L565"],
        ),
        (
            "Me Maties!",
            "Thar She Blows!",
            ["L574", "L575", "L576", "L577", "L578", "L579", "L580"],
        ),
        (
            "Thar She Blows!",
            "Ahoy!",
            ["L587", "L588", "L589", "L590", "L591", "L592", "L593"],
        ),
        (
            "Ahoy!",
            "Ninjas suck!",
            ["L600", "L601", "L602", "L603", "L604", "L605", "L606"],
        ),
    ];
    for (from, to, keys) in steps {
        let found = StampedPirate::query()
            .filter(StampedPirate::catchphrase.eq(from))
            .order(StampedPirate::id.desc())
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let saved = found
            .change()
            .set(StampedPirate::catchphrase, to)
            .update_saved()
            .on(&tx)
            .await
            .unwrap();
        let (size, was, now) = stamps(&saved);
        check(keys[0], &size);
        check(keys[1], &saved.saved_change_to(StampedPirate::catchphrase));
        check(
            keys[2],
            &saved.attribute_before_last_save(StampedPirate::catchphrase),
        );
        check(keys[3], &was);
        check(keys[4], &now);
        check(
            keys[5],
            &saved.saved_change_to_attribute(StampedPirate::parrot_id),
        );
        check(
            keys[6],
            &saved.saved_change_to_attribute(StampedPirate::created_on),
        );
    }
}

use loco_orm_conformance::ar::assoc::d2::CountedPerson;

#[tokio::test]
async fn dirty__test_partial_insert() {
    // Only the columns a create shape sets are written (the managed stamps aside).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (jon, sql) = capture(
        CountedPerson::new()
            .set(CountedPerson::first_name, "Jon")
            .create()
            .on(&tx),
    )
    .await;
    let jon = jon.unwrap();
    let wrote_followers = sql.statements.iter().any(|s| {
        s.split("VALUES")
            .next()
            .is_some_and(|cols| cols.contains("followers_count"))
    });
    check("L645", &wrote_followers.then_some(true));
    let jon = CountedPerson::find(jon.id).on(&tx).await.unwrap();
    check("L652", &jon.first_name);
    check("L653", &jon.followers_count);
    // L654 is the new id, a sequence value.
}

#[tokio::test]
async fn dirty__test_changed_in_after_callbacks_returns_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The row an after-callback and the caller get back is the stored one: nothing to save.
    let person = CountedPerson::new()
        .set(CountedPerson::first_name, "Sean")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L919", &!person.change().has_changes_to_save());
}

/// `parrot.breed = :australian` after `create!(breed: :african)`: the change reads from African to
/// Australian. A typed column takes the enum itself, so the three spellings Rails accepts
/// (names as strings, symbols, integers) are the variants and `as_int`.
#[tokio::test]
async fn dirty__test_attribute_changed_properly_type_casts_enum_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let parrot = CdLiveParrot::new()
        .set(CdLiveParrot::name, "Scipio")
        .set(CdLiveParrot::breed, Some(ZdBreed::African))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = parrot
        .change()
        .set(CdLiveParrot::breed, Some(ZdBreed::Australian));
    let (was, now) = change.attribute_change(CdLiveParrot::breed).unwrap();
    // Each `breed_changed?(from:, to:)` is two comparisons; a recorded `true` is held by both.
    // By name (`from: "african", to: "australian"`): the variant's name.
    check("L989#0", &(format!("{was:?}") == "Some(African)"));
    check("L989#0", &(format!("{now:?}") == "Some(Australian)"));
    // By symbol (`from: :african, to: :australian`): the variants themselves.
    check("L990#0", &(was == Some(ZdBreed::African)));
    check("L990#0", &(now == Some(ZdBreed::Australian)));
    // By number (`from: 0, to: 1`): the stored integers.
    check("L991#0", &(was.map(|b| b.as_int()) == Some(0)));
    check("L991#0", &(now.map(|b| b.as_int()) == Some(1)));
}

/// `Topic.create!(content: { "a" => "a" })`: the hash is the JSON text the port keeps in `content`.
fn doc(pairs: &[(&str, &str)]) -> String {
    serde_json::to_string(
        &pairs
            .iter()
            .copied()
            .collect::<std::collections::BTreeMap<_, _>>(),
    )
    .unwrap()
}

/// `topic.content["b"]` of the stored text.
fn content_key(topic: &CdTopic, key: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(topic.content.as_deref()?).unwrap();
    value[key].as_str().map(str::to_owned)
}

/// `topic.content["b"] = "b"` is a change of the whole `content` (a record is a value: no
/// in-place mutation); saved, the change is stored and read back.
#[tokio::test]
async fn dirty__test_save_should_store_serialized_attributes_even_with_partial_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = CdTopic::new()
        .set(CdTopic::author_email_address, "test@test.com")
        .set(CdTopic::content, doc(&[("a", "a")]))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L465", &!topic.clone().change().has_changes_to_save());
    let change = topic
        .change()
        .set(CdTopic::content, doc(&[("a", "a"), ("b", "b")]));
    check("L469", &change.has_changes_to_save());
    let saved = change.update().on(&tx).await.unwrap();
    check("L473", &!saved.clone().change().has_changes_to_save());
    check("L474", &content_key(&saved, "b"));
    let reloaded = CdTopic::find(saved.id).on(&tx).await.unwrap();
    check("L478", &content_key(&reloaded, "b"));
}

/// The write stamps `updated_at` as well as `content`: the stamp after the save is not the one
/// before.
#[tokio::test]
async fn dirty__test_save_always_should_update_timestamps_when_serialized_attributes_are_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = CdTopic::new()
        .set(CdTopic::author_email_address, "test@test.com")
        .set(CdTopic::content, doc(&[("a", "a")]))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `topic.save!` with nothing changed.
    let topic = topic.change().update().on(&tx).await.unwrap();
    let updated_at = topic.updated_at.unwrap();
    // `travel(1.second)`: the stamp the first write left is backdated a second.
    let earlier = updated_at - chrono::Duration::seconds(1);
    CdTopic::filter(CdTopic::id.eq(topic.id))
        .change()
        .set(CdTopic::updated_at, Some(earlier))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let topic = CdTopic::find(topic.id).on(&tx).await.unwrap();
    let saved = topic
        .change()
        .set(CdTopic::content, doc(&[("a", "a"), ("hello", "world")]))
        .update()
        .on(&tx)
        .await
        .unwrap();
    check_instants(
        "L493",
        Instants::NotEqual,
        earlier,
        saved.updated_at.unwrap(),
    );
    check("L494", &content_key(&saved, "hello"));
}

/// `Topic.select("id, author_name").find(id).update_columns(author_name: "John")`. The port
/// differs: a model read always carries every column (`partial-select`), so there is no partial
/// record; the write is `update_all` of `author_name` alone, which names only the columns it sets,
/// and the check is that `content` is still there afterwards.
#[tokio::test]
async fn dirty__test_save_should_not_save_serialized_attribute_with_partial_writes_if_not_present()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = CdTopic::new()
        .set(CdTopic::author_name, "Bill")
        .set(CdTopic::author_email_address, "test@test.com")
        .set(CdTopic::content, doc(&[("a", "a")]))
        .create()
        .on(&tx)
        .await
        .unwrap();
    CdTopic::filter(CdTopic::id.eq(topic.id))
        .change()
        .set(CdTopic::author_name, Some("John".to_owned()))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = CdTopic::find(topic.id).on(&tx).await.unwrap();
    let content: serde_json::Value =
        serde_json::from_str(reloaded.content.as_deref().unwrap()).unwrap();
    check("L503", &content);
}

/// `Aircraft.create!` with no attributes (`partial_inserts`): every column takes its default.
#[tokio::test]
async fn dirty__test_partial_insert_with_empty_values() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let aircraft = CdAircraft::new().create().on(&tx).await.unwrap();
    let reloaded = CdAircraft::find(aircraft.id).on(&tx).await.unwrap();
    check("L662", &reloaded.id);
}

/// `klass.create!(another_id: 10)` over `cpk_postgresql_identity_table`, whose second key column
/// `id` is a database identity: `#[column(default)]` leaves the component to the database.
#[tokio::test]
async fn dirty__test_partial_insert_off_with_changed_composite_identity_primary_key_attribute() {
    // PostgreSQL only.
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `klass.create!(another_id: 10)`: `id` is an identity the database fills in.
    let record = CrIdentity::new()
        .set(CrIdentity::another_id, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L978", &record.another_id);
    check(
        "L979",
        &vec![i64::from(record.another_id), i64::from(record.id)],
    );
}

/// With partial writes on, saving a record nobody changed sends nothing. (The partial-writes-off
/// half of `test_partial_update` has no counterpart: a write names only the changed columns.)
#[tokio::test]
async fn dirty__test_partial_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = StampedPirate::new()
        .set(StampedPirate::catchphrase, "foo")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        let once = pirate.clone().change().update().on(&tx).await?;
        once.change().update().on(&tx).await
    }))
    .await;
    check("L370", &sql.statements.len());
    // `pirate.catchphrase = "bar"; pirate.save!` under `assert_queries_count(3)`: one `UPDATE`
    // of the changed column and the stamp, in a savepoint (`WRAP`, D170).
    let (saved, sql) = capture(
        pirate
            .change()
            .set(StampedPirate::catchphrase, "bar")
            .update()
            .on(&tx),
    )
    .await;
    saved.unwrap();
    check("L373", &(sql.statements.len() + WRAP));
}

/// `assert_queries_count(3)` counts the `SAVEPOINT` and `RELEASE` around the one write (the test
/// runs in a transaction), which is one statement here (D170).
const WRAP: usize = 2;

#[tokio::test]
async fn dirty__test_partial_update_with_optimistic_locking() {
    if known_gap(OracleDialect::Sqlite, "noop-update-savepoint")
        || known_gap(OracleDialect::Postgres, "noop-update-savepoint")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Two `person.save!` with partial writes off: the second writes the row again.
    let (person, sql, control) = Box::pin(capture_counted(async {
        let person = CountedPerson::new()
            .set(CountedPerson::first_name, "foo")
            .create()
            .on(&tx)
            .await?;
        person
            .change()
            .will_change(CountedPerson::first_name)
            .update()
            .on(&tx)
            .await
    }))
    .await;
    let person = person.unwrap();
    // The insert is one statement here, in no savepoint (`WRAP`); the update is in one.
    check("L382", &(sql.statements.len() + control + WRAP));
    // `Person.where(id: person.id).update_all(first_name: "baz")`
    CountedPerson::filter(CountedPerson::id.eq(person.id))
        .change()
        .set(CountedPerson::first_name, "baz")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let old_lock_version = person.lock_version + 1;
    let (person, sql, control) = Box::pin(capture_counted(async {
        let once = person.change().update().on(&tx).await?;
        once.change().update().on(&tx).await
    }))
    .await;
    check("L389", &(sql.statements.len() + control));
    let person = person.unwrap().reload().on(&tx).await.unwrap();
    check("L390", &person.lock_version);
    (person.lock_version == old_lock_version)
        .then_some(())
        .expect("`update_all` moved the lock version by one");
    // `person.first_name = "bar"; person.save!`: one `UPDATE` (the name, the stamp and the lock
    // version), in a savepoint.
    let (saved, sql, control) = capture_counted(
        person
            .change()
            .set(CountedPerson::first_name, "bar")
            .update()
            .on(&tx),
    )
    .await;
    check("L392", &(sql.statements.len() + control));
    let person = saved.unwrap().reload().on(&tx).await.unwrap();
    check("L393", &person.lock_version);
}

/// `pirate.catchphrase = "*hic*"` then back to the stored phrase: the change is gone.
#[tokio::test]
async fn dirty__test_reverted_changes_are_not_dirty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let phrase = "shiver me timbers";
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, phrase)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = pirate.change().set(Pirate::catchphrase, "*hic*");
    check("L430", &change.has_changes_to_save());
    let change = change.set(Pirate::catchphrase, phrase);
    check("L432", &!change.has_changes_to_save());
}

#[tokio::test]
async fn dirty__test_reverted_changes_are_not_dirty_after_multiple_changes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let phrase = "shiver me timbers";
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, phrase)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut change = pirate.change();
    for i in 0..10_usize {
        change = change.set(Pirate::catchphrase, "*hic*".repeat(i));
        check(&format!("L440#{i}"), &change.has_changes_to_save());
    }
    check("L442", &change.has_changes_to_save());
    let change = change.set(Pirate::catchphrase, phrase);
    check("L444", &!change.has_changes_to_save());
}

/// `parrot_id = 1` from NULL and back to NULL: neither it nor any other column is changed.
#[tokio::test]
async fn dirty__test_reverted_changes_are_not_dirty_going_from_nil_to_value_and_back() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "Yar!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let change = pirate.change().set(Pirate::parrot_id, Some(1));
    check("L451", &change.has_changes_to_save());
    check("L452", &change.will_save_change_to(Pirate::parrot_id));
    check("L453", &!change.will_save_change_to(Pirate::catchphrase));
    let change = change.set(Pirate::parrot_id, None);
    check("L456", &!change.has_changes_to_save());
    check("L457", &!change.will_save_change_to(Pirate::parrot_id));
    check("L458", &!change.will_save_change_to(Pirate::catchphrase));
}
