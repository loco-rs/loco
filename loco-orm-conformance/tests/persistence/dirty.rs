//! `dirty_test.rb` (D123).
//!
//! A record is a value; "dirty" belongs to its changeset. `pirate.catchphrase = "arrr"` is
//! `pirate.change().catchphrase("arrr")`, and `catchphrase_changed?` / `catchphrase_change`
//! / `changes` are `will_save_change_to`, `attribute_change` and `changes()` of that
//! changeset. What `save` changed (`saved_change_to_*`, `saved_changes`) is read from the
//! `Saved` that `update_saved` / `create_saved` return. A brand-new `Pirate.new` is the
//! create shape `Pirate::new()`, which answers the same questions, and a record edited in place
//! (`pirate.catchphrase << " matey!"`) is a `Tracked` one.

use loco_orm::coded::{Coded, Yaml};
use loco_orm::serialized::SerializedBlob;
use loco_orm::types::{Attr, DbIntEnum};
use loco_orm::write::tracked::Tracked;
use loco_orm::zone::{with_zone, TimeZone, ZonedAttr};
use loco_orm::AttributeChange;
use loco_orm_conformance::ar::cd::{CdAircraft, CdLiveParrot, CdTopic, ZdBreed};
use loco_orm_conformance::ar::cr::CrIdentity;
use loco_orm_conformance::ar::Person;
use loco_orm_conformance::grouped;
use loco_orm_conformance::models::{Parrot, Pirate};
use loco_orm_conformance::oracle::{
    check_held, check_pair_equal, known_gap, unchecked, Dialect as OracleDialect,
};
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
    // New record: no changes.
    let pirate = Pirate::new();
    check("L26", &pirate.will_save_change_to(Pirate::catchphrase));
    check(
        "L27",
        &pirate.will_save_change_to(Pirate::non_validated_parrot_id),
    );
    // Change catchphrase.
    let pirate = pirate.set(Pirate::catchphrase, "arrr");
    check("L31", &pirate.will_save_change_to(Pirate::catchphrase));
    let change = pirate.attribute_change(Pirate::catchphrase);
    check("L32", &change.clone().and_then(|(was, _)| was));
    check("L33", &change);
    // Saved: no changes.
    let saved = pirate.create().on(&tx).await.unwrap();
    let change = saved.clone().change();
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
    // A new record's attribute goes back to nil, which is what the copy started from.
    let pirate_dup = Pirate::new_from(&pirate).set(Pirate::catchphrase, None);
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
    let names = |changes: &[AttributeChange<Pirate>]| {
        changes
            .iter()
            .map(|c| c.column().name())
            .collect::<Vec<_>>()
    };
    let pirate = Pirate::new();
    check("L298", &pirate.changes().is_empty());
    check("L299", &names(&pirate.changes()));
    check("L300", &catchphrase_changes(&pirate.changes()));
    let pirate = pirate.set(Pirate::catchphrase, "arrr");
    check("L303", &!pirate.changes().is_empty());
    check(
        "L304",
        &pirate
            .attribute_change(Pirate::catchphrase)
            .and_then(|(was, _)| was),
    );
    check("L305", &names(&pirate.changes()));
    check("L306", &catchphrase_changes(&pirate.changes()));
    let saved = pirate.create().on(&tx).await.unwrap().change();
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
    let pirate = Pirate::new().set(Pirate::catchphrase, "shiver me timbers");
    let mut pirate = Tracked::new(pirate.create().on(&tx).await.unwrap());
    pirate.set(Pirate::catchphrase, "*hic*");
    check("L412", &pirate.changed());
    let pirate = Tracked::new(pirate.reload().on(&tx).await.unwrap());
    check("L414", &!pirate.changed());
}

// ---- saved changes (Person: lock_version, created_at, updated_at) -----------------------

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
    let from_nil = || person.saved_change_from(Person::first_name, None);
    let was = |name: &str| person.saved_change_from(Person::first_name, name);
    let to = |name: &str| person.saved_change_into(Person::first_name, name);
    check("L844", &(from_nil() && to("Sean")));
    check("L845", &from_nil());
    check("L846", &to("Sean"));
    check("L847", &(was("Jim") && to("Sean")));
    check("L848", &was("Jim"));
    check("L849", &to("Jim"));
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
// `Attr<ZonedAttr>` is a zone-aware column, `NaiveDateTime` one that skips the conversion.

use loco_orm_conformance::ar::assoc::d2::StampedPirate;

/// `pirates` with a zone-aware `created_on`. A managed stamp cannot have that type, so the create
/// names it.
#[model(table_name = "pirates")]
struct ZonedPirate {
    id: Id<ZonedPirate>,
    catchphrase: Option<String>,
    created_on: Option<Attr<ZonedAttr>>,
}

/// `Time.zone = "Paris"`.
fn paris() -> TimeZone {
    TimeZone::named("Paris").unwrap()
}

/// A fixed UTC time.
fn noon() -> NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(2012, 12, 1)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap()
}

/// The UTC time `at` as a zone-aware attribute.
fn zoned(at: NaiveDateTime) -> Attr<ZonedAttr> {
    Attr::cast(at).unwrap().unwrap()
}

/// Why `assert_instance_of Time` has no check.
const NAIVE: &str =
    "the field's type is `NaiveDateTime`, so no value of another class can be in it";

/// The body of the two rows over a `created_on` that is not zone-aware: `keys` are the lines
/// new-unchanged, new-nil, saved-unchanged, saved-nil, changed, was-is-a-Time, was-equals-old.
async fn created_on_changes(keys: [&str; 7]) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = StampedPirate::new();
    check(
        keys[0],
        &!pirate.will_save_change_to(StampedPirate::created_on),
    );
    check(keys[1], &pirate.attribute_change(StampedPirate::created_on));
    let pirate = pirate
        .set(StampedPirate::catchphrase, "arrrr, time zone!!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let old = pirate.created_on.unwrap();
    let change = pirate.change();
    check(
        keys[2],
        &!change.will_save_change_to(StampedPirate::created_on),
    );
    check(keys[3], &change.attribute_change(StampedPirate::created_on));
    let change = change.set(StampedPirate::created_on, old + chrono::Duration::days(1));
    check(
        keys[4],
        &change.will_save_change_to(StampedPirate::created_on),
    );
    unchecked(keys[5], &["assert_instance_of"], NAIVE);
    let was = change.attribute_was(StampedPirate::created_on).unwrap();
    check_pair_equal(keys[6], &old, &was);
}

#[tokio::test]
async fn dirty__test_time_attributes_changes_with_time_zone() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    with_zone(paris(), async {
        let pirate = ZonedPirate::new();
        check("L53", &!pirate.will_save_change_to(ZonedPirate::created_on));
        check(
            "L54",
            &pirate
                .attribute_change(ZonedPirate::created_on)
                .is_some()
                .then_some(true),
        );
        let pirate = pirate
            .set(ZonedPirate::catchphrase, "arrrr, time zone!!")
            .set(ZonedPirate::created_on, zoned(noon()))
            .create()
            .on(&tx)
            .await
            .unwrap();
        let old = pirate.created_on.clone().unwrap();
        let change = pirate.change();
        check("L59", &!change.will_save_change_to(ZonedPirate::created_on));
        check(
            "L60",
            &change
                .attribute_change(ZonedPirate::created_on)
                .is_some()
                .then_some(true),
        );
        let yesterday = zoned(old.0.utc().naive_utc() - chrono::Duration::days(1));
        let change = change.set(ZonedPirate::created_on, yesterday);
        check("L65", &change.will_save_change_to(ZonedPirate::created_on));
        let was = change.attribute_was(ZonedPirate::created_on).unwrap();
        // The value before reads in the current zone, as a `TimeWithZone` does.
        check_held("L66", &["assert_kind_of"], was.0.time_zone() == paris());
        check_pair_equal("L67", &old.0.utc(), &was.0.utc());
        let change = change.set(ZonedPirate::created_on, old);
        check("L69", &!change.will_save_change_to(ZonedPirate::created_on));
    })
    .await;
}

#[tokio::test]
async fn dirty__test_time_attributes_changes_without_time_zone_by_skip() {
    with_zone(
        paris(),
        created_on_changes(["L93", "L94", "L99", "L100", "L105", "L108", "L109"]),
    )
    .await;
}

#[tokio::test]
async fn dirty__test_time_attributes_changes_without_time_zone() {
    created_on_changes(["L120", "L121", "L126", "L127", "L132", "L135", "L136"]).await;
}

#[tokio::test]
async fn dirty__test_setting_time_attributes_with_time_zone_field_to_itself_should_not_be_marked_as_a_change(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    with_zone(paris(), async {
        let pirate = ZonedPirate::new()
            .set(ZonedPirate::created_on, zoned(noon()))
            .create()
            .on(&tx)
            .await
            .unwrap();
        let same = pirate.created_on.clone().unwrap();
        check(
            "L80",
            &!pirate
                .change()
                .set(ZonedPirate::created_on, same)
                .will_save_change_to(ZonedPirate::created_on),
        );
    })
    .await;
}

/// `topics` with a zone-aware `written_on`.
#[model(table_name = "topics")]
struct ZonedTopic {
    id: Id<ZonedTopic>,
    written_on: Option<Attr<ZonedAttr>>,
}

#[tokio::test]
async fn dirty__test_datetime_attribute_can_be_updated_with_fractional_seconds() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    with_zone(paris(), async {
        let topic = ZonedTopic::new()
            .set(ZonedTopic::written_on, zoned(noon()))
            .create()
            .on(&tx)
            .await
            .unwrap();
        let later = zoned(noon() + chrono::Duration::milliseconds(300));
        check(
            "L630",
            &topic
                .change()
                .set(ZonedTopic::written_on, later)
                .will_save_change_to(ZonedTopic::written_on),
        );
    })
    .await;
}

/// `Parrot` with `alias_attribute :title, :name` (`parrot.rb`).
#[model(table_name = "parrots", alias_attribute(title = "name"))]
struct TitledParrot {
    id: Id<TitledParrot>,
    name: Option<String>,
}

#[tokio::test]
async fn dirty__test_aliased_attribute_changes() {
    let _cx = Cx::new(FIXTURES).await;
    let parrot = TitledParrot::new();
    check("L144", &!parrot.will_save_change_to(TitledParrot::title));
    check("L145", &parrot.attribute_change(TitledParrot::title));
    let parrot = parrot.set(TitledParrot::name, "Sam");
    check("L148", &parrot.will_save_change_to(TitledParrot::title));
    let title = parrot.attribute_change(TitledParrot::title);
    check("L149", &title.clone().and_then(|(was, _)| was));
    let same = title == parrot.attribute_change(TitledParrot::name);
    check("L150", &title.filter(|_| same));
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
    let mut pirate = Tracked::new(pirate);
    // L318 records the String `catchphrase_will_change!` answers; here it answers nothing.
    pirate.will_change(Pirate::catchphrase);
    check("L319", &pirate.attribute_changed(Pirate::catchphrase));
    // The trace has the array as the later `<<` left it, so the assertion itself is what is held.
    let arr = || Some("arr".to_owned());
    let marked = pirate.attribute_change(Pirate::catchphrase);
    check_held("L320", &["assert_equal"], marked == Some((arr(), arr())));
    pirate.catchphrase.as_mut().unwrap().push_str(" matey!");
    check("L323", &pirate.attribute_changed(Pirate::catchphrase));
    check("L324", &pirate.attribute_change(Pirate::catchphrase));
}

/// `Pirate`, with its `belongs_to :parrot`.
#[model(table_name = "pirates")]
#[belongs_to(parrot: Parrot)]
pub struct ParrotPirate {
    id: Id<ParrotPirate>,
    catchphrase: Option<String>,
    parrot_id: Option<Id<Parrot>>,
}

#[tokio::test]
async fn dirty__test_association_assignment_changes_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = ParrotPirate::new()
        .set(ParrotPirate::catchphrase, "jarl")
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
    let change = pirate.change().set(ParrotPirate::parrot, &parrot);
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

/// Why the empty `previous_changes` of a new and of a reloaded record are not compared.
const UNSAVED: &str =
    "only the `Saved` a write returns has previous changes; a create shape and a record read again have none to ask";

#[tokio::test]
async fn dirty__test_previous_changes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    unchecked("L519", &["assert_equal"], UNSAVED);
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
    let id = saved.saved_change_to(StampedPirate::id).unwrap();
    check_held(
        "L526",
        &["assert_equal"],
        id.0.is_none() && id.1 == Some(saved.id),
    );
    let updated = saved.saved_change_to(StampedPirate::updated_on);
    check("L527", &updated.as_ref().and_then(|c| c.0));
    check_held(
        "L528",
        &["refute_nil"],
        updated.as_ref().and_then(|c| c.1).is_some(),
    );
    let created = saved.saved_change_to(StampedPirate::created_on);
    check("L529", &created.as_ref().and_then(|c| c.0));
    check_held(
        "L530",
        &["refute_nil"],
        created.as_ref().and_then(|c| c.1).is_some(),
    );
    check(
        "L531",
        &saved.saved_change_to_attribute(StampedPirate::parrot_id),
    );

    unchecked("L536", &["assert_equal"], UNSAVED);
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
    let id = saved.saved_change_to(StampedPirate::id).unwrap();
    check_held(
        "L543",
        &["assert_equal"],
        id.0.is_none() && id.1 == Some(saved.id),
    );
    check_held(
        "L544",
        &["assert_includes"],
        saved.saved_change_to_attribute(StampedPirate::updated_on),
    );
    check_held(
        "L545",
        &["assert_includes"],
        saved.saved_change_to_attribute(StampedPirate::created_on),
    );
    check(
        "L546",
        &saved.saved_change_to_attribute(StampedPirate::parrot_id),
    );
    // `pirate.catchphrase = "Yar!!"; pirate.reload`: the record read again starts from the row.
    let mut pirate = Tracked::new(saved.into_record());
    pirate.set(StampedPirate::catchphrase, "Yar!!");
    pirate.changes_applied();
    let pirate = Tracked::new(pirate.reload().on(&tx).await.unwrap());
    let previous: Vec<_> = pirate.previous_changes().iter().map(|c| c.0).collect();
    check(
        "L550",
        &grouped::map(
            previous
                .into_iter()
                .map(|name| (name.to_owned(), name.to_owned()))
                .collect::<std::collections::BTreeMap<_, _>>(),
        ),
    );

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
        check_held(keys[3], &["refute_nil"], was.is_some());
        check_held(keys[4], &["refute_nil"], now.is_some());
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
    // The nested `assert_queries_match(/first_name/)` has no line of its own in the trace.
    let wrote_name = sql.statements.iter().any(|s| s.contains("first_name"));
    check("L645", &(wrote_followers || !wrote_name).then_some(true));
    let jon = CountedPerson::find(jon.id).on(&tx).await.unwrap();
    check("L652", &jon.first_name);
    check("L653", &jon.followers_count);
    check_held("L654", &["refute_nil"], *jon.id.get() > 0);
}

/// `people` with the `after_save` of the test, which raises when a change is still pending.
#[model(table_name = "people", callbacks)]
struct SettledPerson {
    id: Id<SettledPerson>,
    first_name: String,
    #[timestamp(created)]
    created_at: NaiveDateTime,
    #[timestamp(updated)]
    updated_at: NaiveDateTime,
}

/// How often the `after_save` of [`SettledPerson`] ran.
static SETTLED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Callbacks for SettledPerson {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_save_changes(|person, saved| {
            SETTLED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let pending = person.clone().change().has_changes_to_save();
            // `id_in_database.nil?`: a stored row's key is not the default 0.
            if pending || !saved.changed(Self::first_name) || *person.id.get() == 0 {
                return Err(loco_orm::Error::aborted::<Self>(
                    loco_orm::model::Op::Create,
                ));
            }
            Ok(())
        });
    }
}

#[tokio::test]
async fn dirty__test_changed_in_after_callbacks_returns_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = SettledPerson::new()
        .set(SettledPerson::first_name, "Sean")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ran = SETTLED.load(std::sync::atomic::Ordering::SeqCst) == 1;
    check("L919", &(ran && !person.change().has_changes_to_save()));
}

/// `parrot.breed = :australian` after `create!(breed: :african)`: the change reads from African to
/// Australian. A question takes the enum itself; a name and a number are read into it first.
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
    let mut parrot = Tracked::new(parrot);
    parrot.set(CdLiveParrot::breed, Some(ZdBreed::Australian));
    // `breed_changed?(from:, to:)`, the two breeds given by name, as symbols and by number.
    let from_to = |from: Option<ZdBreed>, to: Option<ZdBreed>| {
        parrot.attribute_changed_from(CdLiveParrot::breed, from)
            && parrot.attribute_changed_into(CdLiveParrot::breed, to)
    };
    let named = |name: &str| ZdBreed::from_label(name);
    check("L989#0", &from_to(named("african"), named("australian")));
    check(
        "L990#0",
        &from_to(Some(ZdBreed::African), Some(ZdBreed::Australian)),
    );
    let numbered = |number: i32| ZdBreed::from_int(number);
    check("L991#0", &from_to(numbered(0), numbered(1)));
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

/// `Topic`, whose `content` is `serialize`d as YAML.
#[model(table_name = "topics")]
struct HashTopic {
    id: Id<HashTopic>,
    author_name: Option<String>,
    author_email_address: Option<String>,
    content: Option<Coded<Yaml<std::collections::BTreeMap<String, String>>>>,
    #[timestamp(created)]
    created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    updated_at: Option<NaiveDateTime>,
}

impl HashTopic {
    /// `Topic.new(content: { "a" => "a" })`.
    fn with(content: &[(&str, &str)]) -> loco_orm::Build<Self> {
        let content = content.iter().map(|(k, v)| ((*k).into(), (*v).into()));
        Self::new()
            .set(Self::author_email_address, "test@test.com")
            .set(Self::content, Coded(content.collect()))
    }

    /// `topic.content`, to change in place.
    fn content_mut(&mut self) -> &mut std::collections::BTreeMap<String, String> {
        &mut self.content.as_mut().unwrap().0
    }
}

#[tokio::test]
async fn dirty__test_save_should_store_serialized_attributes_even_with_partial_writes() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = HashTopic::with(&[("a", "a")])
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut topic = Tracked::new(topic);
    check("L465", &!topic.changed());
    topic.content_mut().insert("b".into(), "b".into());
    check("L469", &topic.changed());
    let topic = Tracked::new(topic.change().update().on(&tx).await.unwrap());
    check("L473", &!topic.changed());
    let b = |topic: &HashTopic| topic.content.as_ref().unwrap().0.get("b").cloned();
    check("L474", &b(&topic));
    let topic = topic.reload().on(&tx).await.unwrap();
    check("L478", &b(&topic));
}

/// The write stamps `updated_at` as well as `content`: the stamp after the save is not the one
/// before.
#[tokio::test]
async fn dirty__test_save_always_should_update_timestamps_when_serialized_attributes_are_present() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = HashTopic::with(&[("a", "a")])
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `topic.save!` with nothing changed.
    let topic = topic.change().update().on(&tx).await.unwrap();
    let updated_at = topic.updated_at.unwrap();
    // `travel(1.second)`: the stamp the first write left is backdated a second.
    let earlier = updated_at - chrono::Duration::seconds(1);
    HashTopic::filter(HashTopic::id.eq(topic.id))
        .change()
        .set(HashTopic::updated_at, Some(earlier))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let mut topic = Tracked::new(HashTopic::find(topic.id).on(&tx).await.unwrap());
    topic.content_mut().insert("hello".into(), "world".into());
    let topic = topic.change().update().on(&tx).await.unwrap();
    check_instants(
        "L493",
        Instants::NotEqual,
        earlier,
        topic.updated_at.unwrap(),
    );
    check("L494", &topic.content.unwrap().0.get("hello"));
}

/// `Topic.select("id, author_name").find(id).update_columns(author_name: "John")`: the row read
/// with two columns has no `content`, and the write names `author_name` alone.
#[tokio::test]
async fn dirty__test_save_should_not_save_serialized_attribute_with_partial_writes_if_not_present()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let topic = HashTopic::with(&[("a", "a")])
        .set(HashTopic::author_name, "Bill")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let partial = HashTopic::filter(HashTopic::id.eq(topic.id))
        .select_partial((HashTopic::id, HashTopic::author_name))
        .one()
        .on(&tx)
        .await
        .unwrap();
    // A partly read row has no write of its own: its key finds the row to write.
    let written = HashTopic::filter(HashTopic::id.eq(partial.get(HashTopic::id).unwrap()))
        .change()
        .set(HashTopic::author_name, "John")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = topic.reload().on(&tx).await.unwrap();
    let wrote = written == 1 && reloaded.author_name.as_deref() == Some("John");
    let content = reloaded.content.filter(|_| wrote);
    check("L503", &content.map(|content| grouped::map(content.0)));
}

/// `topics` whose `content` is a serialized list of hashes.
#[model(table_name = "topics")]
struct ListTopic {
    id: Id<ListTopic>,
    author_name: Option<String>,
    content: Option<Coded<Yaml<Vec<std::collections::BTreeMap<String, String>>>>>,
}

#[tokio::test]
async fn dirty__test_changes_to_save_should_not_mutate_array_of_hashes() {
    let _cx = Cx::new(FIXTURES).await;
    let hash = std::collections::BTreeMap::from([("a".to_owned(), "a".to_owned())]);
    let topic = ListTopic::new()
        .set(ListTopic::author_name, "Bill")
        .set(ListTopic::content, Coded(vec![hash]));
    let listed = topic.changes().len();
    let content = topic.attribute(ListTopic::content).filter(|_| listed == 2);
    check(
        "L512",
        &content.map(|c| c.0.into_iter().map(grouped::map).collect::<Vec<_>>()),
    );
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
    // `with_partial_writes(klass, false)`: there is no such switch (D163), an insert always names the
    // columns that are set. That one with every column works too is the known gap.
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
    let _ = known_gap(OracleDialect::current(), "partial-writes-switch");
}

#[tokio::test]
async fn dirty__test_partial_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `with_partial_writes Pirate, false`: there is no such switch (D163), so the second save says that the
    // column will change. Each save is one statement in a savepoint (`WRAP`).
    let (pirate, sql) = Box::pin(capture(async {
        let pirate = StampedPirate::new().set(StampedPirate::catchphrase, "foo");
        let pirate = pirate.create().on(&tx).await?;
        let again = pirate.change().will_change(StampedPirate::catchphrase);
        again.update().on(&tx).await
    }))
    .await;
    let pirate = pirate.unwrap();
    check("L365", &(sql.statements.len() + 2 * WRAP));
    // `1.hour.ago.beginning_of_day`.
    let old = (pirate.updated_on.unwrap() - chrono::Duration::hours(1))
        .date()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    StampedPirate::filter(StampedPirate::id.eq(pirate.id))
        .change()
        .set(StampedPirate::updated_on, Some(old))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let (kept, sql) = Box::pin(capture(async {
        let once = pirate.change().update().on(&tx).await?;
        once.change().update().on(&tx).await
    }))
    .await;
    let kept = kept.unwrap();
    check("L370", &sql.statements.len());
    let reloaded = kept.reload().on(&tx).await.unwrap();
    check_pair_equal("L371", &old, &reloaded.updated_on.unwrap());
    // `pirate.catchphrase = "bar"; pirate.save!` under `assert_queries_count(3)`: one `UPDATE`
    // of the changed column and the stamp, in a savepoint (`WRAP`, D170).
    let (saved, sql) = capture(
        reloaded
            .change()
            .set(StampedPirate::catchphrase, "bar")
            .update()
            .on(&tx),
    )
    .await;
    let saved = saved.unwrap();
    check("L373", &(sql.statements.len() + WRAP));
    let reloaded = saved.reload().on(&tx).await.unwrap();
    check_instants(
        "L374",
        Instants::NotEqual,
        old,
        reloaded.updated_on.unwrap(),
    );
}

/// `assert_queries_count(3)` counts the `SAVEPOINT` and `RELEASE` around the one write (the test
/// runs in a transaction), which is one statement here (D170).
const WRAP: usize = 2;

#[tokio::test]
async fn dirty__test_partial_update_with_optimistic_locking() {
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
    // Each write is one statement in a savepoint.
    check("L382", &(sql.statements.len() + control));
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

/// `binaries` with `serialize :data`.
#[model(table_name = "binaries")]
struct SerializedBinary {
    id: Id<SerializedBinary>,
    data: Option<SerializedBlob<String>>,
}

/// `pirate.catchphrase << " matey!"`: a `Tracked` record is edited in place and lists what changed;
/// a save writes the edit over the record it was wrapped around.
#[tokio::test]
async fn dirty__test_in_place_mutation_detection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Pirate::new()
        .set(Pirate::catchphrase, "arrrr")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut pirate = Tracked::new(created);
    pirate.catchphrase.as_mut().unwrap().push_str(" matey!");
    check("L670", &pirate.attribute_changed(Pirate::catchphrase));
    let change = pirate.attribute_change(Pirate::catchphrase);
    check(
        "L674",
        &grouped::map(
            pirate
                .changed_names()
                .into_iter()
                .map(|name| (name.to_owned(), change.clone().unwrap())),
        ),
    );
    let was = change.and_then(|(was, _)| was);
    check("L675", &was);
    check("L676", &(was.as_deref() == Some("arrrr")));
    check("L677", &(was.as_deref() == Some("anything else")));
    check_held(
        "L678",
        &["assert_includes"],
        pirate
            .changed_attributes()
            .iter()
            .any(|(name, _)| *name == "catchphrase"),
    );
    let phrase = pirate.catchphrase.clone();
    let saved = pirate
        .original()
        .clone()
        .change()
        .set(Pirate::catchphrase, phrase)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let pirate = Tracked::new(saved.reload().on(&tx).await.unwrap());
    check("L683", &pirate.catchphrase);
    check("L684", &!pirate.changed());
}

#[tokio::test]
async fn dirty__test_in_place_mutation_for_binary() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = SerializedBinary::new()
        .set(SerializedBinary::data, SerializedBlob("\\\\foo".to_owned()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut binary = Tracked::new(created);
    check("L695", &!binary.changed());
    // `binary.data = binary.data.dup`.
    let same = binary.data.clone();
    binary.set(SerializedBinary::data, same);
    check("L699", &!binary.changed());
    let last = SerializedBinary::query()
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mut binary = Tracked::new(last);
    check("L703", &!binary.changed());
    binary.data.as_mut().unwrap().0.push_str("bar");
    check("L707", &binary.changed());
}

#[tokio::test]
async fn dirty__test_mutating_and_then_assigning_doesn_t_remove_the_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let created = Pirate::new()
        .set(Pirate::catchphrase, "arrrr")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut pirate = Tracked::new(created);
    pirate.catchphrase.as_mut().unwrap().push_str(" matey!");
    pirate.set(Pirate::catchphrase, "arrrr matey!");
    let change = pirate.attribute_change(Pirate::catchphrase);
    let expected = (Some("arrrr".to_owned()), Some("arrrr matey!".to_owned()));
    check("L802", &(change == Some(expected)));
}

/// `Person.select(:id).first`: a row read with one column has no `first_name`, not a nil one, also
/// after another column was given a value.
#[tokio::test]
async fn dirty__test_attributes_not_selected_are_still_missing_after_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut person = Person::query()
        .select_partial(Person::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_err("L834", &person.get(Person::first_name));
    unchecked(
        "L835",
        &["assert"],
        "a row read with a column list of its own has no save",
    );
    person.set(Person::gender, "M".to_owned());
    check_err("L836", &person.get(Person::first_name));
}

/// `Person.select(:id).first`, then `person.first_name = "Sean"`: `person.changed?`. A `Partial` takes the value and
/// does not tell what was assigned.
#[tokio::test]
async fn dirty__test_attributes_assigned_but_not_selected_are_dirty() {
    for dialect in OracleDialect::ALL {
        if known_gap(dialect, "partial-changes") {
            return;
        }
    }
}
