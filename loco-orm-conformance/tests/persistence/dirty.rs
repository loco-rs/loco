//! `dirty_test.rb` (D123).
//!
//! A record is a value; "dirty" belongs to its changeset. `pirate.catchphrase = "arrr"` is
//! `pirate.change().catchphrase("arrr")`, and `catchphrase_changed?` / `catchphrase_change`
//! / `changes` are `will_save_change_to`, `attribute_change` and `changes()` of that
//! changeset. What `save` changed (`saved_change_to_*`, `saved_changes`) is read from the
//! `Saved` that `update_saved` / `create_saved` return. A Rails test on a brand-new
//! `Pirate.new` reads the same answers from a stored row that has not been touched.

use loco_orm_conformance::grouped;
use loco_orm::AttributeChange;
use loco_orm_conformance::models::Pirate;
use loco_orm_conformance::ar::Person;
use loco_orm_conformance::prelude::*;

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
    let pirate = Pirate::new().create(&tx).await.unwrap();
    // New record: no changes.
    let change = pirate.clone().change();
    check("L26", &change.will_save_change_to(Pirate::catchphrase));
    check("L27", &change.will_save_change_to(Pirate::non_validated_parrot_id));
    // Change catchphrase.
    let change = pirate.change().catchphrase("arrr");
    check("L31", &change.will_save_change_to(Pirate::catchphrase));
    check("L32", &change.attribute_was(Pirate::catchphrase));
    check("L33", &change.attribute_change(Pirate::catchphrase));
    // Saved: no changes.
    let saved = change.update(&tx).await.unwrap();
    let change = saved.clone().change();
    check("L37", &!change.will_save_change_to(Pirate::catchphrase));
    check("L38", &change.attribute_change(Pirate::catchphrase));
    // Same value: no changes.
    let change = saved.change().catchphrase("arrr");
    check("L42", &!change.will_save_change_to(Pirate::catchphrase));
    check("L43", &change.attribute_change(Pirate::catchphrase));
}

#[tokio::test]
async fn dirty__test_restore_attribute() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new().catchphrase("Yar!").create(&tx).await.unwrap();
    let change = pirate.change().catchphrase("Ahoy!");
    check("L157", &change.attribute(Pirate::catchphrase));
    check("L158", &change.attribute_change(Pirate::catchphrase));
    let change = change.restore(Pirate::catchphrase);
    check("L162", &change.attribute_change(Pirate::catchphrase));
    check("L163", &change.attribute(Pirate::catchphrase));
    check("L164", &catchphrase_changes(&change.changes()));
    check("L165", &!change.will_save_change_to(Pirate::catchphrase));
}

#[tokio::test]
async fn dirty__test_integer_zero_to_integer_zero_not_marked_as_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new().parrot_id(0).catchphrase("arrr").create(&tx).await;
    check("L245", &pirate.is_ok());
    let pirate = pirate.unwrap();
    check("L247", &!pirate.clone().change().is_changed());
    check("L250", &!pirate.change().parrot_id(0).is_changed());
}

#[tokio::test]
async fn dirty__test_object_should_be_changed_if_any_attribute_is_changed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new().create(&tx).await.unwrap();
    let change = pirate.clone().change();
    check("L298", &!change.is_changed());
    check("L299", &change.changed().iter().map(|c| c.name()).collect::<Vec<_>>());
    check("L300", &catchphrase_changes(&change.changes()));
    let change = pirate.change().catchphrase("arrr");
    check("L303", &change.is_changed());
    check("L304", &change.attribute_was(Pirate::catchphrase));
    check("L305", &change.changed().iter().map(|c| c.name()).collect::<Vec<_>>());
    check("L306", &catchphrase_changes(&change.changes()));
    let saved = change.update(&tx).await.unwrap().change();
    check("L309", &!saved.is_changed());
    check("L310", &saved.changed().iter().map(|c| c.name()).collect::<Vec<_>>());
    check("L311", &catchphrase_changes(&saved.changes()));
}

#[tokio::test]
async fn dirty__test_reload_should_clear_changed_attributes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new().catchphrase("shiver me timbers").create(&tx).await.unwrap();
    check("L412", &pirate.clone().change().catchphrase("*hic*").is_changed());
    // `reload` is a fresh find of the row.
    let reloaded = Pirate::query().filter(Pirate::id.eq(pirate.id)).one(&tx).await.unwrap();
    check("L414", &!reloaded.change().is_changed());
}

// ---- saved changes (Person: lock_version, created_at, updated_at) -----------------------

/// `from:` / `to:` of `saved_change_to_first_name?`: `None` leaves that side free.
fn saved_to(
    saved: &loco_orm::Saved<Person>,
    from: Option<Option<&str>>,
    to: Option<Option<&str>>,
) -> bool {
    saved.saved_change_to(Person::first_name).is_some_and(|(was, now)| {
        from.is_none_or(|f| was.as_deref() == f) && to.is_none_or(|t| now.as_deref() == t)
    })
}

#[tokio::test]
async fn dirty__test_saved_change_to_attribute_returns_whether_a_change_occurred_in_the_last_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new().first_name("Sean").create_saved(&tx).await.unwrap();
    check("L842", &person.saved_change_to_attribute(Person::first_name));
    check("L843", &!person.saved_change_to_attribute(Person::gender));
    check("L844", &saved_to(&person, Some(None), Some(Some("Sean"))));
    check("L845", &saved_to(&person, Some(None), None));
    check("L846", &saved_to(&person, None, Some(Some("Sean"))));
    check("L847", &saved_to(&person, Some(Some("Jim")), Some(Some("Sean"))));
    check("L848", &saved_to(&person, Some(Some("Jim")), None));
    check("L849", &saved_to(&person, None, Some(Some("Jim"))));
}

#[tokio::test]
async fn dirty__test_saved_change_to_attribute_returns_the_change_that_occurred_in_the_last_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new().first_name("Sean").gender("M").create_saved(&tx).await.unwrap();
    // `first_name` is NOT NULL here, so the first value Rails calls `nil` is a missing one.
    check("L855", &person.saved_change_to(Person::first_name).map(|(was, now)| (was, now)));
    check("L856", &person.saved_change_to(Person::gender));
    let person = person.into_record().change().first_name("Jim").update_saved(&tx).await.unwrap();
    check("L860", &person.saved_change_to(Person::first_name));
    check("L861", &person.saved_change_to(Person::gender));
}

#[tokio::test]
async fn dirty__test_attribute_before_last_save_returns_the_original_value_before_saving() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Person::new().first_name("Sean").gender("M").create_saved(&tx).await.unwrap();
    check("L867", &created.attribute_before_last_save(Person::first_name));
    check("L868", &created.attribute_before_last_save(Person::gender));
    // An unsaved `first_name = "Jim"` does not move the last save.
    let pending = (*created).clone().change().first_name("Jim");
    check("L872", &created.attribute_before_last_save(Person::first_name));
    check("L873", &created.attribute_before_last_save(Person::gender));
    let saved = pending.update_saved(&tx).await.unwrap();
    check("L877", &saved.attribute_before_last_save(Person::first_name));
    check("L878", &saved.attribute_before_last_save(Person::gender));
}

#[tokio::test]
async fn dirty__test_saved_changes_returns_whether_the_last_call_to_save_changed_anything() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new().first_name("Sean").create_saved(&tx).await.unwrap();
    check("L884", &person.has_saved_changes());
    let again = person.into_record().change().update_saved(&tx).await.unwrap();
    check("L888", &!again.has_saved_changes());
}

#[tokio::test]
async fn dirty__test_saved_changes_returns_a_hash_of_all_the_changes_that_occurred() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::new().first_name("Sean").gender("M").create_saved(&tx).await.unwrap();
    check("L894", &person.saved_change_to(Person::first_name));
    check("L895", &person.saved_change_to(Person::gender));
    let mut keys: Vec<&str> = person.saved_changes().iter().map(|c| c.column().name()).collect();
    keys.sort_unstable();
    check("L896", &keys);
    let person = person.into_record().change().first_name("Jim").update_saved(&tx).await.unwrap();
    check("L902", &person.saved_change_to(Person::first_name));
    let mut keys: Vec<&str> = person.saved_changes().iter().map(|c| c.column().name()).collect();
    keys.sort_unstable();
    check("L903", &keys);
}
