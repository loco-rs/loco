//! `nested_attributes_test.rb` (unit N2, D124).
//!
//! `pirate.update(ship_attributes: {..})` is `Graph::of(&pirate).nested(Pirate::ship,
//! ShipParams::new()..)` (`Graph::update(pirate.change()..)` with a changed column); `_destroy`
//! and the truthy spellings are the serde `ShipParams` read from JSON. Rails' assertions on the
//! in-memory association target after an assignment read `graph.targets(..)` before the save, or
//! what `save` stored where the target is a stored record. Rows that need Ruby-only state (class
//! option hashes, `stub`) are `na`. Rails runs the collection rows on `birds` (has_many) and
//! `parrots` (has_and_belongs_to_many); the ports run on both.
use loco_orm::load::inverse_of;
use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::ar::cr::{CrBook, CrChapter, CrChapterParams};
use loco_orm_conformance::ar::hc;
use loco_orm_conformance::ar::na;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_relation_sql, use_class};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts"];

const CATCH: &str = "Don' botharrr talkin' like one, savvy?";

/// `Pirate.create!(catchphrase: ..)`, `@pirate.create_ship(name: ..)`.
async fn pirate_with_ship(tx: &Transaction<'_>) -> (Pirate, Ship) {
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(tx)
        .await
        .unwrap();
    let ship = pirate
        .assoc(Pirate::ship)
        .create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .on(tx)
        .await
        .unwrap();
    (pirate, ship)
}

/// `Ship.new(..)`, `@ship.build_pirate(catchphrase: "Aye")`, `@ship.save!`.
async fn ship_with_pirate(tx: &Transaction<'_>) -> (Ship, Pirate) {
    let ship = Graph::create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .belongs_to(Ship::pirate, Pirate::new().set(Pirate::catchphrase, "Aye"))
        .save()
        .on(tx)
        .await
        .unwrap();
    let pirate = Pirate::find(ship.pirate_id.unwrap()).on(tx).await.unwrap();
    (ship, pirate)
}

/// The two birds of the `has_many` setup.
pub(crate) async fn pirate_with_birds(tx: &Transaction<'_>) -> (Pirate, Bird, Bird) {
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(tx)
        .await
        .unwrap();
    let one = pirate
        .assoc(Pirate::birds)
        .create(Bird::new().set(Bird::name, "Posideons Killer"))
        .on(tx)
        .await
        .unwrap();
    let two = pirate
        .assoc(Pirate::birds)
        .create(Bird::new().set(Bird::name, "Killer bandita Dionne"))
        .on(tx)
        .await
        .unwrap();
    (pirate, one, two)
}

/// `Hash` / JSON params, the way a controller receives them.
fn ship<S: AsRef<str>>(json: S) -> ShipParams {
    serde_json::from_str(json.as_ref()).unwrap()
}

fn pirate_params<S: AsRef<str>>(json: S) -> PirateParams {
    serde_json::from_str(json.as_ref()).unwrap()
}

pub(crate) fn birds<S: AsRef<str>>(json: S) -> NestedMany<BirdParams> {
    serde_json::from_str(json.as_ref()).unwrap()
}

async fn ship_of(pirate: &Pirate, tx: &Transaction<'_>) -> Option<Ship> {
    pirate.related(Pirate::ship).first().on(tx).await.unwrap()
}

async fn bird_names(pirate: &Pirate, tx: &Transaction<'_>) -> Vec<String> {
    pirate
        .related(Pirate::birds)
        .order(Bird::id)
        .all()
        .on(tx)
        .await
        .unwrap()
        .into_iter()
        .filter_map(|b| b.name)
        .collect()
}

async fn bird_count(pirate: &Pirate, tx: &Transaction<'_>) -> i64 {
    pirate.related(Pirate::birds).count().on(tx).await.unwrap()
}

const fn autosave<R: loco_orm::__private::Relation>(_: R) -> Option<bool> {
    R::AUTOSAVE
}

const TRUTHY: [&str; 4] = ["1", "\"1\"", "true", "\"true\""];
const FALSY: [&str; 5] = ["null", "\"0\"", "0", "\"false\"", "false"];

// ---- in general ------------------------------------------------------------------------------

#[tokio::test]
async fn nested_attributes__test_should_not_build_a_new_record_using_reject_all_even_if_destroy_is_given(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&pirate)
        .nested(
            Pirate::birds_all_blank,
            birds(r#"[{"name": "", "color": "", "_destroy": "0"}]"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    // `assert_empty pirate.birds_with_reject_all_blank` records the relation, unloaded.
    let (rows, sql) = capture(pirate.related(Pirate::birds_all_blank).all().on(&tx)).await;
    // Rails records the unloaded relation (SQL checked below, not rows); `assert_empty` also
    // requires the rows to be none, which the oracle has no value for.
    if let Some(row) = rows.unwrap().first() {
        panic!("assert_empty: the relation reached {row:?}");
    }
    check_relation_sql("L46", &sql);
}

#[tokio::test]
async fn nested_attributes__test_should_not_build_a_new_record_if_reject_all_blank_returns_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&pirate)
        .nested(
            Pirate::birds_all_blank,
            birds(r#"[{"name": "", "color": ""}]"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let (rows, sql) = capture(pirate.related(Pirate::birds_all_blank).all().on(&tx)).await;
    // Rails records the unloaded relation (SQL checked below, not rows); `assert_empty` also
    // requires the rows to be none, which the oracle has no value for.
    if let Some(row) = rows.unwrap().first() {
        panic!("assert_empty: the relation reached {row:?}");
    }
    check_relation_sql("L54", &sql);
}

#[tokio::test]
async fn nested_attributes__test_should_build_a_new_record_if_reject_all_blank_does_not_return_false(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let params: BirdParams = serde_json::from_str(r#"{"name": "Tweetie", "color": ""}"#).unwrap();
    Graph::of(&pirate)
        .nested(Pirate::birds_all_blank, params)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let birds = pirate
        .related(Pirate::birds_all_blank)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L62", &i64::try_from(birds.len()).unwrap());
    check("L63", &birds[0].name);
}

#[tokio::test]
async fn nested_attributes__test_should_disable_allow_destroy_by_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    let params = ship(format!(r#"{{"_destroy": true, "id": {}}}"#, ship_.id.get()));
    Graph::of(&pirate)
        .nested(Pirate::ship_plain, params)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L88", &Ship::find(ship_.id).on(&tx).await.unwrap());
}

#[tokio::test]
async fn nested_attributes__test_reject_if_with_indifferent_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = Ship::query().count().on(&tx).await.unwrap();
    let pirate = Graph::create(Pirate::new().set(Pirate::catchphrase, "Stop wastin' me time"))
        .nested(Pirate::ship_named, ship(r#"{"name": "Hello Pearl"}"#))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let _ = pirate;
    check(
        "L124",
        &(Ship::query().count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn nested_attributes__test_reject_if_with_a_proc_which_returns_true_always_for_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, "Stop wastin' me time")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let ship_ = pirate
        .assoc(Pirate::ship)
        .create(Ship::new().set(Ship::name, "s1"))
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&pirate)
        .nested(
            Pirate::ship_rejected,
            ship(format!(r#"{{"name": "s2", "id": {}}}"#, ship_.id.get())),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L132", &Ship::find(ship_.id).on(&tx).await.unwrap().name);
}

#[tokio::test]
async fn nested_attributes__test_reject_if_with_a_proc_which_returns_true_always_for_has_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new()
        .set(Human::name, "John")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let interest = human
        .assoc(Human::interests)
        .create(Interest::new().set(Interest::topic, "photography"))
        .on(&tx)
        .await
        .unwrap();
    let params: InterestParams = serde_json::from_str(&format!(
        r#"{{"topic": "gardening", "id": {}}}"#,
        interest.id.get()
    ))
    .unwrap();
    Graph::of(&human)
        .nested(Human::interests_rejected, params)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L154",
        &Interest::find(interest.id).on(&tx).await.unwrap().topic,
    );
}

#[tokio::test]
async fn nested_attributes__test_destroy_works_independent_of_reject_if() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = na::Human::new()
        .set(na::Human::name, "Jon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let interest = human
        .assoc(na::Human::interests)
        .create(na::Interest::new().set(na::Interest::topic, "the ladies"))
        .on(&tx)
        .await
        .unwrap();
    let params: na::InterestParams = serde_json::from_str(&format!(
        r#"{{"_destroy": "1", "id": {}}}"#,
        interest.id.get()
    ))
    .unwrap();
    Graph::of(&human)
        .nested(na::Human::interests_rejected_destroy, params)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let (rows, sql) = capture(human.related(na::Human::interests).all().on(&tx)).await;
    // Rails records the unloaded relation (SQL checked below, not rows); `assert_empty` also
    // requires the rows to be none, which the oracle has no value for.
    if let Some(row) = rows.unwrap().first() {
        panic!("assert_empty: the relation reached {row:?}");
    }
    check_relation_sql("L162", &sql);
}

#[tokio::test]
async fn nested_attributes__test_reject_if_is_not_short_circuited_if_allow_destroy_is_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Graph::create(Pirate::new().set(Pirate::catchphrase, "Stop wastin' me time"))
        .nested(
            Pirate::ship_golden,
            ship(r#"{"name": "White Pearl", "_destroy": "1"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = ship_of(&pirate, &tx).await.unwrap();
    check("L169", &current.name);
    Graph::of(&pirate)
        .nested(
            Pirate::ship_golden,
            ship(format!(
                r#"{{"id": {}, "name": "The Golden Hind", "_destroy": "1"}}"#,
                current.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L172", &ship_of(&pirate, &tx).await.unwrap().name);
    Graph::of(&pirate)
        .nested(
            Pirate::ship_golden,
            ship(format!(
                r#"{{"id": {}, "name": "Black Pearl", "_destroy": "1"}}"#,
                current.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L175", &ship_of(&pirate, &tx).await.unwrap().name);
}

#[tokio::test]
async fn nested_attributes__test_has_many_association_updating_a_single_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new()
        .set(Human::name, "John")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let interest = human
        .assoc(Human::interests)
        .create(Interest::new().set(Interest::topic, "photography"))
        .on(&tx)
        .await
        .unwrap();
    // A single record's attributes (with an `id`) instead of a list.
    let params: NestedMany<InterestParams> = serde_json::from_str(&format!(
        r#"{{"topic": "gardening", "id": {}}}"#,
        interest.id.get()
    ))
    .unwrap();
    Graph::of(&human)
        .nested(Human::interests, params)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L183",
        &Interest::find(interest.id).on(&tx).await.unwrap().topic,
    );
}

#[tokio::test]
async fn nested_attributes__test_reject_if_with_blank_nested_attributes_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = Graph::create(Pirate::new().set(Pirate::catchphrase, "Stop wastin' me time"))
        .nested(Pirate::ship_with_id, ship(r#"{"id": ""}"#))
        .save()
        .on(&tx)
        .await;
    check("L192", &saved.is_ok());
}

#[tokio::test]
async fn nested_attributes__test_first_and_array_index_zero_methods_return_the_same_value_when_nested_attributes_are_set_to_update_existing_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new()
        .set(Human::name, "John")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let interest = human
        .assoc(Human::interests)
        .create(Interest::new().set(Interest::topic, "gardening"))
        .on(&tx)
        .await
        .unwrap();
    let human = Human::find(human.id).on(&tx).await.unwrap();
    let params = InterestParams::new().id(interest.id).topic("gardening");
    let graph = Graph::of(&human).nested(Human::interests, params);
    // `human.interests.first` and `human.interests[0]`, before any save.
    let targets = graph.targets(Human::interests);
    check("L201", &targets.first().unwrap().get(Interest::topic));
    if targets[0].key_text() != Some(interest.id.get().to_string()) {
        panic!("the target is the stored interest");
    }
}

// ---- has_one ---------------------------------------------------------------------------------

#[tokio::test]
async fn nested_attributes__test_should_build_a_new_record_if_there_is_no_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    ship_.clone().destroy().on(&tx).await.unwrap();
    let graph =
        Graph::of(&pirate).nested(Pirate::ship, ship(r#"{"name": "Davy Jones Gold Dagger"}"#));
    let targets = graph.targets(Pirate::ship);
    check("L273", &targets[0].new_record());
    check("L274", &targets[0].get(Ship::name));
}

#[tokio::test]
async fn nested_attributes__test_should_not_build_a_new_record_if_there_is_no_id_and_destroy_is_truthy(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    ship_.clone().destroy().on(&tx).await.unwrap();
    Graph::of(&pirate)
        .nested(
            Pirate::ship,
            ship(r#"{"name": "Davy Jones Gold Dagger", "_destroy": "1"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L281", &ship_of(&pirate, &tx).await.map(|s| s.id));
}

#[tokio::test]
async fn nested_attributes__test_should_not_build_a_new_record_if_a_reject_if_proc_returns_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    ship_.clone().destroy().on(&tx).await.unwrap();
    Graph::of(&pirate)
        .nested(Pirate::ship, ship("{}"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L288", &ship_of(&pirate, &tx).await.map(|s| s.id));
}

#[tokio::test]
async fn nested_attributes__test_should_replace_an_existing_record_if_there_is_no_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    let graph =
        Graph::of(&pirate).nested(Pirate::ship, ship(r#"{"name": "Davy Jones Gold Dagger"}"#));
    let targets = graph.targets(Pirate::ship);
    check("L294", &targets[0].new_record());
    check("L295", &targets[0].get(Ship::name));
    graph.save().on(&tx).await.unwrap();
    // The old ship keeps its name.
    check("L296", &Ship::find(ship_.id).on(&tx).await.unwrap().name);
}

#[tokio::test]
async fn nested_attributes__test_should_not_replace_an_existing_record_if_there_is_no_id_and_destroy_is_truthy(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _ship_) = pirate_with_ship(&tx).await;
    Graph::of(&pirate)
        .nested(
            Pirate::ship,
            ship(r#"{"name": "Davy Jones Gold Dagger", "_destroy": "1"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = ship_of(&pirate, &tx).await.unwrap();
    check("L302", &current);
    check("L303", &current.name);
}

#[tokio::test]
async fn nested_attributes__test_should_modify_an_existing_record_if_there_is_a_matching_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    Graph::of(&pirate)
        .nested(
            Pirate::ship,
            ship(format!(
                r#"{{"id": {}, "name": "Davy Jones Gold Dagger"}}"#,
                ship_.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = ship_of(&pirate, &tx).await.unwrap();
    check("L309", &current);
    check("L310", &current.name);
}

#[tokio::test]
async fn nested_attributes__test_should_raise_recordnotfound_if_an_id_is_given_but_doesnt_return_a_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _) = pirate_with_ship(&tx).await;
    let saved = Graph::of(&pirate)
        .nested(Pirate::ship, ship(r#"{"id": 1234567890}"#))
        .save()
        .on(&tx)
        .await;
    check_err("L314", &saved);
    check("L317", &saved.unwrap_err().to_string());
}

#[tokio::test]
async fn nested_attributes__test_should_take_a_hash_with_string_keys_and_update_the_associated_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    Graph::of(&pirate)
        .nested(
            Pirate::ship,
            ship(format!(
                r#"{{"id": "{}", "name": "Davy Jones Gold Dagger"}}"#,
                ship_.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = ship_of(&pirate, &tx).await.unwrap();
    check("L323", &current);
    check("L324", &current.name);
}

#[tokio::test]
async fn nested_attributes__test_should_destroy_an_existing_record_if_there_is_a_matching_id_and_destroy_is_truthy(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    ship_.clone().destroy().on(&tx).await.unwrap();
    for (i, truth) in TRUTHY.iter().enumerate() {
        let made = pirate
            .assoc(Pirate::ship)
            .create(Ship::new().set(Ship::name, "Mister Pablo"))
            .on(&tx)
            .await
            .unwrap();
        let params = ship(format!(
            r#"{{"id": {}, "_destroy": {truth}}}"#,
            made.id.get()
        ));
        Graph::of(&pirate)
            .nested(Pirate::ship, params)
            .save()
            .on(&tx)
            .await
            .unwrap();
        check(
            &format!("L342#{i}"),
            &ship_of(&pirate, &tx).await.map(|s| s.id),
        );
        check_err(&format!("L343#{i}"), &Ship::find(made.id).on(&tx).await);
    }
}

#[tokio::test]
async fn nested_attributes__test_should_not_destroy_an_existing_record_if_destroy_is_not_truthy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    for (i, not_truth) in FALSY.iter().enumerate() {
        let params = ship(format!(
            r#"{{"id": {}, "_destroy": {not_truth}}}"#,
            ship_.id.get()
        ));
        Graph::of(&pirate)
            .nested(Pirate::ship, params)
            .save()
            .on(&tx)
            .await
            .unwrap();
        let current = ship_of(&pirate, &tx).await.unwrap();
        check(&format!("L351#{i}"), &current);
    }
}

#[tokio::test]
async fn nested_attributes__test_should_not_destroy_an_existing_record_if_allow_destroy_is_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    Graph::of(&pirate)
        .nested(
            Pirate::ship_keep,
            ship(format!(r#"{{"id": {}, "_destroy": "1"}}"#, ship_.id.get())),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L360", &ship_of(&pirate, &tx).await.unwrap());
}

#[tokio::test]
async fn nested_attributes__test_should_work_with_update_as_well() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    Graph::update(pirate.clone().change().set(Pirate::catchphrase, "Arr"))
        .nested(
            Pirate::ship,
            ship(format!(
                r#"{{"id": {}, "name": "Mister Pablo"}}"#,
                ship_.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L376",
        &Pirate::find(pirate.id).on(&tx).await.unwrap().catchphrase,
    );
    check("L377", &ship_of(&pirate, &tx).await.unwrap().name);
}

#[tokio::test]
async fn nested_attributes__test_should_not_destroy_the_associated_model_until_the_parent_is_saved()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    let graph = Graph::of(&pirate).nested(
        Pirate::ship,
        ship(format!(r#"{{"id": {}, "_destroy": "1"}}"#, ship_.id.get())),
    );
    // `destroyed?` of `pirate.ship` is a flag of the Ruby object. A destroyed record is no value
    // here (`destroy` takes it), so L392 and L397 read whether the row is there; the flag itself
    // is not checked.
    check("L392", &Ship::find(ship_.id).on(&tx).await.is_ok());
    let targets = graph.targets(Pirate::ship);
    check_held(
        "L393",
        &["assert_predicate"],
        targets.len() == 1 && targets[0].marked_for_destruction(),
    );
    graph.save().on(&tx).await.unwrap();
    check("L397", &Ship::find(ship_.id).on(&tx).await.is_err());
    check("L398", &ship_of(&pirate, &tx).await.map(|s| s.id));
}

#[tokio::test]
async fn nested_attributes__test_should_accept_update_only_option() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    Graph::of(&pirate)
        .nested(
            Pirate::update_only_ship,
            ship(format!(
                r#"{{"id": {}, "name": "Mayflower"}}"#,
                ship_.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L407", &ship_of(&pirate, &tx).await.unwrap().name);
}

#[tokio::test]
async fn nested_attributes__test_should_create_new_model_when_nothing_is_there_and_update_only_is_true(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    ship_.destroy().on(&tx).await.unwrap();
    Graph::of(&pirate)
        .nested(Pirate::update_only_ship, ship(r#"{"name": "Mayflower"}"#))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L415", &ship_of(&pirate, &tx).await.unwrap());
}

#[tokio::test]
async fn nested_attributes__test_should_update_existing_when_update_only_is_true_and_no_id_is_given(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    ship_.destroy().on(&tx).await.unwrap();
    let made = pirate
        .assoc(Pirate::update_only_ship)
        .create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&pirate)
        .nested(Pirate::update_only_ship, ship(r#"{"name": "Mayflower"}"#))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L424", &Ship::find(made.id).on(&tx).await.unwrap().name);
    check("L425", &ship_of(&pirate, &tx).await.unwrap());
}

#[tokio::test]
async fn nested_attributes__test_should_update_existing_when_update_only_is_true_and_id_is_given() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    ship_.destroy().on(&tx).await.unwrap();
    let made = pirate
        .assoc(Pirate::update_only_ship)
        .create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&pirate)
        .nested(
            Pirate::update_only_ship,
            ship(format!(
                r#"{{"name": "Mayflower", "id": {}}}"#,
                made.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L434", &Ship::find(made.id).on(&tx).await.unwrap().name);
    check("L435", &ship_of(&pirate, &tx).await.unwrap());
}

// ---- belongs_to ------------------------------------------------------------------------------

async fn pirate_of(ship: &Ship, tx: &Transaction<'_>) -> Option<Pirate> {
    ship.related(Ship::pirate).first().on(tx).await.unwrap()
}

fn pirate_p<S: AsRef<str>>(json: S) -> PirateParams {
    pirate_params(json)
}

#[tokio::test]
async fn nested_attributes__test_should_build_a_new_record_if_there_is_no_id_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    pirate.clone().destroy().on(&tx).await.unwrap();
    let ship_ = Ship::find(ship_.id).on(&tx).await.unwrap();
    let graph = Graph::of(&ship_).nested(Ship::pirate, pirate_p(r#"{"catchphrase": "Arr"}"#));
    let targets = graph.targets(Ship::pirate);
    check("L474", &targets[0].new_record());
    check("L475", &targets[0].get(Pirate::catchphrase));
}

#[tokio::test]
async fn nested_attributes__test_should_not_build_a_new_record_if_there_is_no_id_and_destroy_is_truthy_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    pirate.destroy().on(&tx).await.unwrap();
    let ship_ = Ship::find(ship_.id).on(&tx).await.unwrap();
    let graph = Graph::of(&ship_).nested(
        Ship::pirate,
        pirate_p(r#"{"catchphrase": "Arr", "_destroy": "1"}"#),
    );
    check_held(
        "L482",
        &["assert_nil"],
        graph.targets(Ship::pirate).is_empty(),
    );
    graph.save().on(&tx).await.unwrap();
    let ship_ = Ship::find(ship_.id).on(&tx).await.unwrap();
    if pirate_of(&ship_, &tx).await.is_some() {
        panic!("the save built no pirate");
    }
}

#[tokio::test]
async fn nested_attributes__test_should_not_build_a_new_record_if_a_reject_if_proc_returns_false_2()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    pirate.destroy().on(&tx).await.unwrap();
    let ship_ = Ship::find(ship_.id).on(&tx).await.unwrap();
    let graph = Graph::of(&ship_).nested(Ship::pirate, pirate_p("{}"));
    check_held(
        "L489",
        &["assert_nil"],
        graph.targets(Ship::pirate).is_empty(),
    );
    graph.save().on(&tx).await.unwrap();
    let ship_ = Ship::find(ship_.id).on(&tx).await.unwrap();
    if pirate_of(&ship_, &tx).await.is_some() {
        panic!("the save built no pirate");
    }
}

#[tokio::test]
async fn nested_attributes__test_should_replace_an_existing_record_if_there_is_no_id_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    let graph = Graph::of(&ship_).nested(Ship::pirate, pirate_p(r#"{"catchphrase": "Arr"}"#));
    let targets = graph.targets(Ship::pirate);
    check("L495", &targets[0].new_record());
    check("L496", &targets[0].get(Pirate::catchphrase));
    graph.save().on(&tx).await.unwrap();
    check(
        "L497",
        &Pirate::find(pirate.id).on(&tx).await.unwrap().catchphrase,
    );
}

#[tokio::test]
async fn nested_attributes__test_should_not_replace_an_existing_record_if_there_is_no_id_and_destroy_is_truthy_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    Graph::of(&ship_)
        .nested(
            Ship::pirate,
            pirate_p(r#"{"catchphrase": "Arr", "_destroy": "1"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = pirate_of(&Ship::find(ship_.id).on(&tx).await.unwrap(), &tx)
        .await
        .unwrap();
    check("L503", &current);
    check("L504", &current.catchphrase);
    let _ = pirate;
}

#[tokio::test]
async fn nested_attributes__test_should_modify_an_existing_record_if_there_is_a_matching_id_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    Graph::of(&ship_)
        .nested(
            Ship::pirate,
            pirate_p(format!(
                r#"{{"id": {}, "catchphrase": "Arr"}}"#,
                pirate.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = pirate_of(&Ship::find(ship_.id).on(&tx).await.unwrap(), &tx)
        .await
        .unwrap();
    check("L510", &current);
    check("L511", &current.catchphrase);
}

#[tokio::test]
async fn nested_attributes__test_should_raise_recordnotfound_if_an_id_is_given_but_doesnt_return_a_record_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, _) = ship_with_pirate(&tx).await;
    let saved = Graph::of(&ship_)
        .nested(Ship::pirate, pirate_p(r#"{"id": 1234567890}"#))
        .save()
        .on(&tx)
        .await;
    check_err("L515", &saved);
    check("L518", &saved.unwrap_err().to_string());
}

#[tokio::test]
async fn nested_attributes__test_should_take_a_hash_with_string_keys_and_update_the_associated_model_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    Graph::of(&ship_)
        .nested(
            Ship::pirate,
            pirate_p(format!(
                r#"{{"id": "{}", "catchphrase": "Arr"}}"#,
                pirate.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = pirate_of(&Ship::find(ship_.id).on(&tx).await.unwrap(), &tx)
        .await
        .unwrap();
    check("L524", &current);
    check("L525", &current.catchphrase);
}

#[tokio::test]
async fn nested_attributes__test_should_destroy_an_existing_record_if_there_is_a_matching_id_and_destroy_is_truthy_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    pirate.destroy().on(&tx).await.unwrap();
    let mut ship_ = Ship::find(ship_.id).on(&tx).await.unwrap();
    for (i, truth) in TRUTHY.iter().enumerate() {
        let made = Pirate::new()
            .set(Pirate::catchphrase, "Arr")
            .create()
            .on(&tx)
            .await
            .unwrap();
        ship_ = Graph::update(ship_.change().set(Ship::pirate_id, made.id))
            .save()
            .on(&tx)
            .await
            .unwrap();
        let params = pirate_p(format!(
            r#"{{"id": {}, "_destroy": {truth}}}"#,
            made.id.get()
        ));
        ship_ = Graph::of(&ship_)
            .nested(Ship::pirate, params)
            .save()
            .on(&tx)
            .await
            .unwrap();
        check_err(&format!("L541#{i}"), &Pirate::find(made.id).on(&tx).await);
    }
}

#[tokio::test]
async fn nested_attributes__test_should_unset_association_when_an_existing_record_is_destroyed() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    let saved = Graph::of(&ship_)
        .nested(
            Ship::pirate,
            pirate_p(format!(
                r#"{{"id": {}, "_destroy": true}}"#,
                pirate.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    // `assert_empty Pirate.where(id: pirate.id)` is a relation in the trace,
    // so the port asserts that it reaches no row.
    let rows = Pirate::query()
        .filter(Pirate::id.eq(pirate.id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    if let Some(row) = rows.first() {
        panic!("L549: the pirate is destroyed, got {row:?}");
    }
    check("L550", &saved.pirate_id.map(|id| id.get().to_owned()));
    check(
        "L551",
        &pirate_of(&saved, &tx).await.map(|p| p.id.get().to_owned()),
    );
    let reloaded = Ship::find(ship_.id).on(&tx).await.unwrap();
    let rows = Pirate::query()
        .filter(Pirate::id.eq(pirate.id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    if let Some(row) = rows.first() {
        panic!("L554: the pirate is destroyed, got {row:?}");
    }
    check("L555", &reloaded.pirate_id.map(|id| id.get().to_owned()));
    check(
        "L556",
        &pirate_of(&reloaded, &tx)
            .await
            .map(|p| p.id.get().to_owned()),
    );
}

#[tokio::test]
async fn nested_attributes__test_should_not_destroy_an_existing_record_if_destroy_is_not_truthy_2()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    for (i, not_truth) in FALSY.iter().enumerate() {
        let params = pirate_p(format!(
            r#"{{"id": {}, "_destroy": {not_truth}}}"#,
            pirate.id.get()
        ));
        Graph::of(&ship_)
            .nested(Ship::pirate, params)
            .save()
            .on(&tx)
            .await
            .unwrap();
        check(
            &format!("L562#{i}"),
            &Pirate::find(pirate.id).on(&tx).await.unwrap(),
        );
    }
}

#[tokio::test]
async fn nested_attributes__test_should_not_destroy_an_existing_record_if_allow_destroy_is_false_2()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    Graph::of(&ship_)
        .nested(
            Ship::pirate_keep,
            pirate_p(format!(r#"{{"id": {}, "_destroy": "1"}}"#, pirate.id.get())),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L570", &Pirate::find(pirate.id).on(&tx).await.unwrap());
}

#[tokio::test]
async fn nested_attributes__test_should_work_with_update_as_well_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, _) = ship_with_pirate(&tx).await;
    Graph::update(ship_.clone().change().set(Ship::name, "Mister Pablo"))
        .nested(Ship::pirate, pirate_p(r#"{"catchphrase": "Arr"}"#))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = Ship::find(ship_.id).on(&tx).await.unwrap();
    check("L579", &reloaded.name);
    check(
        "L580",
        &pirate_of(&reloaded, &tx).await.unwrap().catchphrase,
    );
}

#[tokio::test]
async fn nested_attributes__test_should_not_destroy_the_associated_model_until_the_parent_is_saved_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    let graph = Graph::of(&ship_).nested(
        Ship::pirate,
        pirate_p(format!(
            r#"{{"id": {}, "_destroy": true}}"#,
            pirate.id.get()
        )),
    );
    check("L587", &Pirate::find(pirate.id).on(&tx).await.unwrap());
    graph.save().on(&tx).await.unwrap();
    check_err("L589", &Pirate::find(pirate.id).on(&tx).await);
}

#[tokio::test]
async fn nested_attributes__test_should_create_new_model_when_nothing_is_there_and_update_only_is_true_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    pirate.clone().destroy().on(&tx).await.unwrap();
    let ship_ = Ship::find(ship_.id).on(&tx).await.unwrap();
    let graph = Graph::of(&ship_).nested(
        Ship::update_only_pirate,
        pirate_p(r#"{"catchphrase": "Arr"}"#),
    );
    // The entry of an `update_only` relation builds a new pirate when the ship has none.
    let targets = graph.targets(Ship::update_only_pirate);
    let fresh = targets[0].new_record() && pirate_of(&ship_, &tx).await.is_none();
    check("L600", &fresh);
    graph.save().on(&tx).await.unwrap();
}

#[tokio::test]
async fn nested_attributes__test_should_update_existing_when_update_only_is_true_and_no_id_is_given_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    pirate.destroy().on(&tx).await.unwrap();
    let made = Graph::of(&ship_)
        .nested(
            Ship::update_only_pirate,
            pirate_p(r#"{"catchphrase": "Aye"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let made = Pirate::find(made.update_only_pirate_id.unwrap())
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&Ship::find(ship_.id).on(&tx).await.unwrap())
        .nested(
            Ship::update_only_pirate,
            pirate_p(r#"{"catchphrase": "Arr"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = Pirate::find(made.id).on(&tx).await.unwrap();
    check("L608", &current.catchphrase);
    // `@ship.reload.update_only_pirate`: read through the ship.
    let through = Ship::find(ship_.id)
        .on(&tx)
        .await
        .unwrap()
        .related(Ship::update_only_pirate)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L609", &through);
}

#[tokio::test]
async fn nested_attributes__test_should_update_existing_when_update_only_is_true_and_id_is_given_2()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    pirate.destroy().on(&tx).await.unwrap();
    let made = Graph::of(&ship_)
        .nested(
            Ship::update_only_pirate,
            pirate_p(r#"{"catchphrase": "Aye"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let made = Pirate::find(made.update_only_pirate_id.unwrap())
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&Ship::find(ship_.id).on(&tx).await.unwrap())
        .nested(
            Ship::update_only_pirate,
            pirate_p(format!(
                r#"{{"catchphrase": "Arr", "id": {}}}"#,
                made.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let current = Pirate::find(made.id).on(&tx).await.unwrap();
    check("L618", &current.catchphrase);
    // `@ship.reload.update_only_pirate`: read through the ship.
    let through = Ship::find(ship_.id)
        .on(&tx)
        .await
        .unwrap()
        .related(Ship::update_only_pirate)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L619", &through);
}

#[tokio::test]
async fn nested_attributes__test_should_destroy_existing_when_update_only_is_true_and_id_is_given_and_is_marked_for_destruction_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    pirate.destroy().on(&tx).await.unwrap();
    let made = Graph::of(&ship_)
        .nested(
            Ship::update_only_pirate_destroy,
            pirate_p(r#"{"catchphrase": "Aye"}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let made = Pirate::find(made.update_only_pirate_id.unwrap())
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&Ship::find(ship_.id).on(&tx).await.unwrap())
        .nested(
            Ship::update_only_pirate_destroy,
            pirate_p(format!(
                r#"{{"catchphrase": "Arr", "id": {}, "_destroy": true}}"#,
                made.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check_err("L629", &Pirate::find(made.id).on(&tx).await);
}

// ---- collections (has_many :birds) -----------------------------------------------------------

#[tokio::test]
async fn nested_attributes__test_should_save_only_one_association_on_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Graph::create(Pirate::new().set(Pirate::catchphrase, "Arr"))
        .nested(
            Pirate::birds,
            birds(r#"{"foo": {"name": "Grace OMalley"}}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L659", &bird_count(&pirate, &tx).await);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = Graph::create(hc::Pirate::new().set(hc::Pirate::catchphrase, "Arr"))
        .nested(
            hc::Pirate::parrots,
            hc_parrots(r#"{"foo": {"name": "Grace OMalley"}}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let parrots = pirate.related(hc::Pirate::parrots).count();
    check("L659", &parrots.on(&tx).await.unwrap());
}

fn alternate(one: &Bird, two: &Bird) -> String {
    format!(
        r#"{{"foo": {{"id": {}, "name": "Grace OMalley"}}, "bar": {{"id": {}, "name": "Privateers Greed"}}}}"#,
        one.id.get(),
        two.id.get()
    )
}

/// The alternate params plus one more entry (`"baz" => {..}`).
fn alternate_plus(one: &Bird, two: &Bird, entry: &str) -> String {
    let base = alternate(one, two);
    format!(r#"{},"baz": {entry}}}"#, &base[..base.len() - 1])
}

async fn two_names(one: &Bird, two: &Bird, tx: &Transaction<'_>) -> Vec<Option<String>> {
    vec![
        Bird::find(one.id).on(tx).await.unwrap().name,
        Bird::find(two.id).on(tx).await.unwrap().name,
    ]
}

#[tokio::test]
async fn nested_attributes__test_should_take_a_hash_with_string_keys_and_assign_the_attributes_to_the_associated_models(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    Graph::of(&pirate)
        .nested(Pirate::birds, birds(alternate(&one, &two)))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L665", &two_names(&one, &two, &tx).await);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let params = hc_alternate(&pirate, "", &tx).await;
    hc_save(&pirate, &params, &tx).await.unwrap();
    check("L665", &hc_names(&pirate, &tx).await);
}

#[tokio::test]
async fn nested_attributes__test_should_take_an_array_and_assign_the_attributes_to_the_associated_models(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    let list = vec![
        BirdParams::new().id(one.id).name("Grace OMalley"),
        BirdParams::new().id(two.id).name("Privateers Greed"),
    ];
    Graph::of(&pirate)
        .nested(Pirate::birds, list)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L671", &two_names(&one, &two, &tx).await);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let held = hc_rows(&pirate, &tx).await;
    let list = vec![
        hc::ParrotParams::new().id(held[0].id).name("Grace OMalley"),
        hc::ParrotParams::new()
            .id(held[1].id)
            .name("Privateers Greed"),
    ];
    Graph::of(&pirate)
        .nested(hc::Pirate::parrots, list)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L671", &hc_names(&pirate, &tx).await);
}

#[tokio::test]
async fn nested_attributes__test_should_also_work_with_a_hashwithindifferentaccess_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, _) = pirate_with_birds(&tx).await;
    Graph::of(&pirate)
        .nested(
            Pirate::birds,
            birds(format!(
                r#"{{"foo": {{"id": {}, "name": "Grace OMalley"}}}}"#,
                one.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L677", &Bird::find(one.id).on(&tx).await.unwrap().name);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let first = hc_rows(&pirate, &tx).await.remove(0);
    let params = format!(
        r#"{{"foo": {{"id": {}, "name": "Grace OMalley"}}}}"#,
        first.id.get()
    );
    hc_save(&pirate, &params, &tx).await.unwrap();
    check("L677", &hc_names(&pirate, &tx).await[0]);
}

#[tokio::test]
async fn nested_attributes__test_should_not_load_association_when_updating_existing_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, _) = pirate_with_birds(&tx).await;
    let (graph, sql) = capture(async {
        Graph::of(&pirate).nested(
            Pirate::birds,
            vec![BirdParams::new().id(one.id).name("Grace OMalley")],
        )
    })
    .await;
    // `refute_predicate loaded?`: a graph holds no loaded collection to ask, so the statements
    // tell. Assigning reads nothing at all.
    check("L689", &sql.statements.is_empty());
    let (saved, sql) = capture(graph.save().on(&tx)).await;
    saved.unwrap();
    // `refute_predicate loaded?`: one read of the named id, one write, no read of the collection.
    check("L692", &(sql.statements.len() == 2));
    check("L693", &Bird::find(one.id).on(&tx).await.unwrap().name);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let first = hc_rows(&pirate, &tx).await.remove(0);
    let params = vec![hc::ParrotParams::new().id(first.id).name("Grace OMalley")];
    let (graph, sql) =
        capture(async { Graph::of(&pirate).nested(hc::Pirate::parrots, params) }).await;
    check("L689", &sql.statements.is_empty());
    let (saved, sql) = capture(graph.save().on(&tx)).await;
    saved.unwrap();
    check("L692", &(sql.statements.len() == 2));
    check("L693", &hc_names(&pirate, &tx).await[0]);
}

#[tokio::test]
async fn nested_attributes__test_should_raise_recordnotfound_if_an_id_is_given_but_doesnt_return_a_record_3(
) {
    let cx = Cx::new(FIXTURES).await;
    loco_orm_conformance::oracle::use_class("HasMany");
    let tx = cx.tx().await;
    let (pirate, _, _) = pirate_with_birds(&tx).await;
    let saved = Graph::of(&pirate)
        .nested(
            Pirate::birds,
            vec![BirdParams::new().id(Id::<Bird>::new(1_234_567_890))],
        )
        .save()
        .on(&tx)
        .await;
    check_err("L739", &saved);
    check("L742", &saved.unwrap_err().to_string());
    // The same on `parrots` (has_and_belongs_to_many), in a fresh database: the ids are in the
    // message.
    drop(tx);
    drop(cx);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = hc_pirate_with_parrots(&tx).await;
    let saved = hc_save(&pirate, &format!(r#"[{{"id": {}}}]"#, 1_234_567_890), &tx).await;
    check_err("L739", &saved);
    check("L742", &saved.unwrap_err().to_string());
}

#[tokio::test]
async fn nested_attributes__test_should_raise_recordnotfound_if_an_id_belonging_to_a_different_record_is_given(
) {
    let cx = Cx::new(FIXTURES).await;
    loco_orm_conformance::oracle::use_class("HasMany");
    let tx = cx.tx().await;
    let (pirate, _, _) = pirate_with_birds(&tx).await;
    let other = Pirate::new()
        .set(Pirate::catchphrase, "Ahoy!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let child = other
        .assoc(Pirate::birds)
        .create(Bird::new().set(Bird::name, "Buccaneers Servant"))
        .on(&tx)
        .await
        .unwrap();
    let saved = Graph::of(&pirate)
        .nested(Pirate::birds, vec![BirdParams::new().id(child.id)])
        .save()
        .on(&tx)
        .await;
    check_err("L749", &saved);
    check("L752", &saved.unwrap_err().to_string());
    // The same on `parrots` (has_and_belongs_to_many), in a fresh database: the ids are in the
    // message.
    drop(tx);
    drop(cx);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = hc_pirate_with_parrots(&tx).await;
    let other = hc::Pirate::new()
        .set(hc::Pirate::catchphrase, "Ahoy!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let child = other
        .assoc(hc::Pirate::parrots)
        .create(hc::Parrot::new().set(hc::Parrot::name, "Buccaneers Servant"))
        .on(&tx)
        .await
        .unwrap();
    let saved = hc_save(&pirate, &format!(r#"[{{"id": {}}}]"#, child.id.get()), &tx).await;
    check_err("L749", &saved);
    check("L752", &saved.unwrap_err().to_string());
}

#[tokio::test]
async fn nested_attributes__test_should_ignore_new_associated_records_with_truthy_destroy_attribute(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _, _) = pirate_with_birds(&tx).await;
    for bird in pirate.related(Pirate::birds).all().on(&tx).await.unwrap() {
        bird.destroy().on(&tx).await.unwrap();
    }
    Graph::of(&pirate)
        .nested(
            Pirate::birds,
            birds(r#"{"foo": {"name": "Grace OMalley"}, "bar": {"name": "Privateers Greed", "_destroy": "1"}}"#),
        )
        .save().on(&tx)
        .await
        .unwrap();
    check("L783", &bird_count(&pirate, &tx).await);
    check("L784", &bird_names(&pirate, &tx).await[0]);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    for parrot in hc_rows(&pirate, &tx).await {
        parrot.destroy().on(&tx).await.unwrap();
    }
    let json = r#"{"foo": {"name": "Grace OMalley"}, "bar": {"name": "Privateers Greed", "_destroy": "1"}}"#;
    hc_save(&pirate, json, &tx).await.unwrap();
    let names = hc_names(&pirate, &tx).await;
    check("L783", &names.len());
    check("L784", &names[0]);
}

#[tokio::test]
async fn nested_attributes__test_should_ignore_new_associated_records_if_a_reject_if_proc_returns_false(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    let before = bird_count(&pirate, &tx).await;
    let json = format!(
        r#"{{"baz": {{}}, "foo": {{"id": {}, "name": "Grace OMalley"}}, "bar": {{"id": {}, "name": "x"}}}}"#,
        one.id.get(),
        two.id.get()
    );
    Graph::of(&pirate)
        .nested(Pirate::birds, birds(json))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L789", &(bird_count(&pirate, &tx).await - before));
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let before = hc_rows(&pirate, &tx).await.len();
    let params = hc_alternate(&pirate, r#", "baz": {}"#, &tx).await;
    hc_save(&pirate, &params, &tx).await.unwrap();
    check("L789", &hc_diff(hc_rows(&pirate, &tx).await.len(), before));
}

#[tokio::test]
async fn nested_attributes__test_should_work_with_update_as_well_3() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, _) = pirate_with_birds(&tx).await;
    Graph::update(pirate.clone().change().set(Pirate::catchphrase, "Arr"))
        .nested(
            Pirate::birds,
            birds(format!(
                r#"{{"foo": {{"id": {}, "name": "Grace OMalley"}}}}"#,
                one.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L817", &Bird::find(one.id).on(&tx).await.unwrap().name);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let first = hc_rows(&pirate, &tx).await.remove(0);
    let params = format!(
        r#"{{"foo": {{"id": {}, "name": "Grace OMalley"}}}}"#,
        first.id.get()
    );
    Graph::update(pirate.clone().change().set(hc::Pirate::catchphrase, "Arr"))
        .nested(hc::Pirate::parrots, hc_parrots(&params))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L817", &hc_names(&pirate, &tx).await[0]);
}

#[tokio::test]
async fn nested_attributes__test_should_update_existing_records_and_add_new_ones_that_have_no_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    let before = bird_count(&pirate, &tx).await;
    let json = alternate_plus(&one, &two, r#"{"name": "Buccaneers Servant"}"#);
    Graph::of(&pirate)
        .nested(Pirate::birds, birds(json))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L822", &(bird_count(&pirate, &tx).await - before));
    check_unordered(
        "L825",
        &serde_json::json!({"__set": bird_names(&pirate, &tx).await}),
    );
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let before = hc_names(&pirate, &tx).await.len();
    let json = hc_alternate(&pirate, r#", "baz": {"name": "Buccaneers Servant"}"#, &tx).await;
    hc_save(&pirate, &json, &tx).await.unwrap();
    let names = hc_names(&pirate, &tx).await;
    check("L822", &(names.len() - before));
    check_unordered("L825", &serde_json::json!({"__set": names}));
}

#[tokio::test]
async fn nested_attributes__test_should_be_possible_to_destroy_a_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    for (i, truth) in ["\"1\"", "1", "\"true\"", "true"].iter().enumerate() {
        let record = pirate
            .assoc(Pirate::birds)
            .create(Bird::new().set(Bird::name, "Grace OMalley"))
            .on(&tx)
            .await
            .unwrap();
        let json = alternate_plus(
            &one,
            &two,
            &format!(r#"{{"id": {}, "_destroy": {truth}}}"#, record.id.get()),
        );
        let before = bird_count(&pirate, &tx).await;
        Graph::of(&pirate)
            .nested(Pirate::birds, birds(json))
            .save()
            .on(&tx)
            .await
            .unwrap();
        check(
            &format!("L835#{i}"),
            &(bird_count(&pirate, &tx).await - before),
        );
    }
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    for (i, truth) in ["\"1\"", "1", "\"true\"", "true"].iter().enumerate() {
        let record = pirate
            .assoc(hc::Pirate::parrots)
            .create(hc::Parrot::new().set(hc::Parrot::name, "Grace OMalley"))
            .on(&tx)
            .await
            .unwrap();
        let before = hc_rows(&pirate, &tx).await.len();
        let entry = format!(
            r#", "baz": {{"id": {}, "_destroy": {truth}}}"#,
            record.id.get()
        );
        let json = hc_alternate(&pirate, &entry, &tx).await;
        hc_save(&pirate, &json, &tx).await.unwrap();
        let left = hc_rows(&pirate, &tx).await;
        if left.iter().any(|p| p.id == record.id) {
            panic!("the marked parrot is gone");
        }
        check(&format!("L835#{i}"), &hc_diff(left.len(), before));
    }
}

#[tokio::test]
async fn nested_attributes__test_should_not_destroy_the_associated_model_with_a_non_truthy_argument(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    for (i, falsy) in ["null", "\"\"", "\"0\"", "0", "\"false\"", "false"]
        .iter()
        .enumerate()
    {
        let json = format!(
            r#"{{"foo": {{"id": {}, "name": "Grace OMalley", "_destroy": {falsy}}}, "bar": {{"id": {}, "name": "Privateers Greed"}}}}"#,
            one.id.get(),
            two.id.get()
        );
        let before = bird_count(&pirate, &tx).await;
        Graph::of(&pirate)
            .nested(Pirate::birds, birds(json))
            .save()
            .on(&tx)
            .await
            .unwrap();
        check(
            &format!("L844#{i}"),
            &(bird_count(&pirate, &tx).await - before),
        );
    }
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let held = hc_rows(&pirate, &tx).await;
    let one = held[0].id.get();
    for (i, falsy) in ["null", "\"\"", "\"0\"", "0", "\"false\"", "false"]
        .iter()
        .enumerate()
    {
        let before = hc_rows(&pirate, &tx).await.len();
        let json = format!(r#"[{{"id": {one}, "name": "Grace OMalley", "_destroy": {falsy}}}]"#);
        hc_save(&pirate, &json, &tx).await.unwrap();
        let left = hc_rows(&pirate, &tx).await.len();
        check(&format!("L844#{i}"), &hc_diff(left, before));
    }
}

#[tokio::test]
async fn nested_attributes__test_should_not_destroy_the_associated_model_until_the_parent_is_saved_3(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    let json = alternate_plus(
        &one,
        &two,
        &format!(r#"{{"id": {}, "_destroy": true}}"#, one.id.get()),
    );
    let graph = Graph::of(&pirate).nested(Pirate::birds, birds(json));
    let before = bird_count(&pirate, &tx).await;
    check("L851", &(bird_count(&pirate, &tx).await - before));
    graph.save().on(&tx).await.unwrap();
    check("L854", &(bird_count(&pirate, &tx).await - before));
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let held = hc_rows(&pirate, &tx).await;
    let one = held[0].id.get();
    let before = hc_rows(&pirate, &tx).await.len();
    let graph = Graph::of(&pirate).nested(
        hc::Pirate::parrots,
        hc_parrots(&format!(r#"[{{"id": {one}, "_destroy": true}}]"#)),
    );
    let assigned = hc_rows(&pirate, &tx).await.len();
    check("L851", &hc_diff(assigned, before));
    graph.save().on(&tx).await.unwrap();
    let left = hc_rows(&pirate, &tx).await.len();
    check("L854", &hc_diff(left, assigned));
}

#[tokio::test]
async fn nested_attributes__test_should_automatically_enable_autosave_on_the_association() {
    let _cx = Cx::new(FIXTURES).await;
    check("L402", &(autosave(Pirate::ship) == Some(true)));
}

#[tokio::test]
async fn nested_attributes__test_should_automatically_enable_autosave_on_the_association_2() {
    let _cx = Cx::new(FIXTURES).await;
    check("L593", &(autosave(Ship::pirate) == Some(true)));
}

#[tokio::test]
async fn nested_attributes__test_should_automatically_enable_autosave_on_the_association_3() {
    let _cx = Cx::new(FIXTURES).await;
    check("L858", &(autosave(Pirate::birds) == Some(true)));
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    check("L858", &(autosave(hc::Pirate::parrots) == Some(true)));
}

#[tokio::test]
async fn nested_attributes__test_should_destroy_existing_when_update_only_is_true_and_id_is_given_and_is_marked_for_destruction(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    ship_.destroy().on(&tx).await.unwrap();
    let made = pirate
        .assoc(Pirate::update_only_ship_destroy)
        .create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .on(&tx)
        .await
        .unwrap();
    Graph::of(&pirate)
        .nested(
            Pirate::update_only_ship_destroy,
            ship(format!(
                r#"{{"name": "Mayflower", "id": {}, "_destroy": true}}"#,
                made.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L445", &ship_of(&pirate, &tx).await.map(|s| s.id));
    check_err("L446", &Ship::find(made.id).on(&tx).await);
}

#[tokio::test]
async fn nested_attributes__test_should_take_a_hash_and_assign_the_attributes_to_the_associated_models(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    Graph::of(&pirate)
        .nested(Pirate::birds, birds(alternate(&one, &two)))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let names = bird_names(&pirate, &tx).await;
    check("L682", &names[0]);
    check("L683", &names[1]);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    hc_save(&pirate, &hc_alternate(&pirate, "", &tx).await, &tx)
        .await
        .unwrap();
    let names = hc_names(&pirate, &tx).await;
    check("L682", &names[0]);
    check("L683", &names[1]);
}

#[tokio::test]
async fn nested_attributes__test_should_automatically_build_new_associated_models_for_each_entry_in_a_hash_where_the_id_is_missing(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, one, two) = pirate_with_birds(&tx).await;
    one.destroy().on(&tx).await.unwrap();
    two.destroy().on(&tx).await.unwrap();
    let params = r#"{"foo": {"name": "Grace OMalley"}, "bar": {"name": "Privateers Greed"}}"#;
    let graph = Graph::of(&pirate).nested(Pirate::birds, birds(params));
    let targets = graph.targets(Pirate::birds);
    check("L761", &targets[0].new_record());
    check("L762", &targets[0].get(Bird::name));
    check("L764", &targets[1].new_record());
    check("L765", &targets[1].get(Bird::name));
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    for parrot in hc_rows(&pirate, &tx).await {
        parrot.destroy().on(&tx).await.unwrap();
    }
    let graph = Graph::of(&pirate).nested(hc::Pirate::parrots, hc_parrots(params));
    let targets = graph.targets(hc::Pirate::parrots);
    check("L761", &targets[0].new_record());
    check("L762", &targets[0].get(hc::Parrot::name));
    check("L764", &targets[1].new_record());
    check("L765", &targets[1].get(hc::Parrot::name));
}

#[tokio::test]
async fn nested_attributes__test_should_sort_the_hash_by_the_keys_before_building_new_associated_models(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, _, _) = pirate_with_birds(&tx).await;
    Graph::of(&pirate)
        .nested(
            Pirate::birds,
            birds(r#"{"123726353": {"name": "Grace OMalley"}, "2": {"name": "Privateers Greed"}}"#),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let names = bird_names(&pirate, &tx).await;
    check_unordered("L800", &serde_json::json!({"__set": names}));
    // Despite the test's name Rails keeps the hash's own order (`values`), as does `NestedMany`.
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let params = r#"{"123726353": {"name": "Grace OMalley"}, "2": {"name": "Privateers Greed"}}"#;
    hc_save(&pirate, params, &tx).await.unwrap();
    let names = hc_names(&pirate, &tx).await;
    check_unordered("L800", &serde_json::json!({"__set": names}));
}

// ---- unit NA (D194) ---------------------------------------------------------------------------

#[tokio::test]
async fn nested_attributes__test_should_not_create_duplicates_with_create_with() {
    // `Human.create_with(interests_attributes: [..]).find_or_create_by!(name: ..)`: the nested
    // params ride on the scoped create (`Query::create_with_nested`); a hit creates nothing.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = na::Interest::query().count().on(&tx).await.unwrap();
    let params: Vec<na::InterestParams> =
        serde_json::from_str(r#"[{"topic": "Pirate king"}]"#).unwrap();
    na::Human::query()
        .create_with_nested(na::Human::interests, params)
        .find_or_create_by(
            na::Human::name.eq("Monkey D. Luffy"),
            na::Human::new().set(na::Human::name, "Monkey D. Luffy"),
        )
        .on(&tx)
        .await
        .unwrap();
    let after = na::Interest::query().count().on(&tx).await.unwrap();
    check("L231/1:assert_equal", &(after - before));
}

#[tokio::test]
async fn nested_attributes__test_updating_models_with_cpk_provided_as_strings() {
    // `Cpk::Book.chapters` is a has_many over the composite foreign key `(author_id, book_id)`;
    // the nested `id` arrives as the strings `["1", "3"]` and is parsed onto the key's own types.
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let params: NestedMany<CrChapterParams> =
        serde_json::from_str(r#"{"id": ["1", "3"], "title": "New title"}"#).unwrap();
    // Rails' recorded window holds the two creates as well: 2 inserts, the read of the named
    // chapter by its composite key, and its one update.
    let (book, sql) = Box::pin(capture(async {
        let book = CrBook::new()
            .set(CrBook::author_id, Id::new(1))
            .set(CrBook::id, 2)
            .set(CrBook::shop_id, 3)
            .create()
            .on(&tx)
            .await
            .unwrap();
        book.assoc(CrBook::chapters)
            .create(
                CrChapter::new()
                    .set(CrChapter::author_id, Id::new(1))
                    .set(CrChapter::id, 3)
                    .set(CrChapter::title, "Title"),
            )
            .on(&tx)
            .await
            .unwrap();
        Graph::of(&book)
            .nested(CrBook::chapters, params)
            .save()
            .on(&tx)
            .await
            .unwrap();
        book
    }))
    .await;
    check("L244", &i64::try_from(sql.statements.len()).unwrap());
    let chapters = book.related(CrBook::chapters).all().on(&tx).await.unwrap();
    check("L247", &i64::try_from(chapters.len()).unwrap());
    check("L248", &chapters[0].title);
}

#[tokio::test]
async fn nested_attributes__test_validate_presence_of_parent_works_with_inverse_of() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L863",
        &Sym::new(inverse_of(na::Human::interests).unwrap().name),
    );
    check(
        "L864",
        &Sym::new(inverse_of(na::Interest::human).unwrap().name),
    );
    let humans = na::Human::query().count().on(&tx).await.unwrap();
    let interests = na::Interest::query().count().on(&tx).await.unwrap();
    let params: NestedMany<na::InterestParams> =
        serde_json::from_str(r#"[{"topic": "Cars"}, {"topic": "Sports"}]"#).unwrap();
    let human = Graph::create(na::Human::new().set(na::Human::name, "John"))
        .nested(na::Human::interests, params)
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L868/0:assert_equal",
        &human
            .related(na::Human::interests)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L868/3:assert_equal",
        &(na::Interest::query().count().on(&tx).await.unwrap() - interests),
    );
    check(
        "L868/6:assert_equal",
        &(na::Human::query().count().on(&tx).await.unwrap() - humans),
    );
}

/// `Pirate.create!(..)` with two parrots, `@pirate.parrots.create!(name: ..)` (the habtm setup of
/// `TestNestedAttributesOnAHasAndBelongsToManyAssociation`).
pub(crate) async fn hc_pirate_with_parrots(tx: &Transaction<'_>) -> hc::Pirate {
    let pirate = hc::Pirate::new()
        .set(hc::Pirate::catchphrase, CATCH)
        .create()
        .on(tx)
        .await
        .unwrap();
    for name in ["Posideons Killer", "Killer bandita Dionne"] {
        pirate
            .assoc(hc::Pirate::parrots)
            .create(hc::Parrot::new().set(hc::Parrot::name, name))
            .on(tx)
            .await
            .unwrap();
    }
    pirate
}

pub(crate) fn hc_parrots(json: &str) -> NestedMany<hc::ParrotParams> {
    serde_json::from_str(json).unwrap()
}

/// `@pirate.parrots_attributes = ..; @pirate.save`
async fn hc_save(
    pirate: &hc::Pirate,
    json: &str,
    tx: &Transaction<'_>,
) -> loco_orm::Result<hc::Pirate> {
    Graph::of(pirate)
        .nested(hc::Pirate::parrots, hc_parrots(json))
        .save()
        .on(tx)
        .await
}

/// `@pirate.parrots`, read again.
pub(crate) async fn hc_rows(pirate: &hc::Pirate, tx: &Transaction<'_>) -> Vec<hc::Parrot> {
    let parrots = pirate.related(hc::Pirate::parrots).order(hc::Parrot::id);
    parrots.all().on(tx).await.unwrap()
}

/// `@pirate.parrots.map(&:name)`
async fn hc_names(pirate: &hc::Pirate, tx: &Transaction<'_>) -> Vec<Option<String>> {
    let parrots = hc_rows(pirate, tx).await;
    parrots.into_iter().map(|p| p.name).collect()
}

/// `@alternate_params` for the first two parrots, with `more` entries after them.
async fn hc_alternate(pirate: &hc::Pirate, more: &str, tx: &Transaction<'_>) -> String {
    let held = hc_rows(pirate, tx).await;
    format!(
        r#"{{"foo": {{"id": {}, "name": "Grace OMalley"}}, "bar": {{"id": {}, "name": "Privateers Greed"}}{more}}}"#,
        held[0].id.get(),
        held[1].id.get()
    )
}

/// The change in a count.
fn hc_diff(now: usize, before: usize) -> i64 {
    i64::try_from(now).unwrap() - i64::try_from(before).unwrap()
}

#[tokio::test]
async fn nested_attributes__test_can_use_symbols_as_object_identifier() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The position keys (`foo`, `bar`) are only labels.
    let params = r#"{"foo": {"name": "Lovely Day"}, "bar": {"name": "Blown Away"}}"#;
    use_class("HasMany");
    let (pirate, _, _) = pirate_with_birds(&tx).await;
    let graph = Graph::of(&pirate).nested(Pirate::birds, birds(params));
    let saved = graph.save().on(&tx).await.map(|_| true);
    check("L880", &saved);
    // The same on `parrots` (has_and_belongs_to_many).
    use_class("HasAndBelongsToMany");
    let pirate = hc_pirate_with_parrots(&tx).await;
    let saved = hc_save(&pirate, params, &tx).await.map(|_| true);
    check("L880", &saved);
}

/// The limit rows run in three classes: `limit: 2`, `limit: :parrots_limit`, `limit: proc { 2 }`.
macro_rules! each_limit {
    ($rel:ident => $body:block) => {
        use_class("LimitNumeric");
        let $rel = hc::Pirate::parrots_limited;
        $body
        use_class("LimitSymbol");
        let $rel = hc::Pirate::parrots_limited_of;
        $body
        use_class("LimitProc");
        let $rel = hc::Pirate::parrots_limited_fn;
        $body
    };
}

#[tokio::test]
async fn nested_attributes__test_limit_with_less_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    each_limit!(rel => {
        let pirate = hc::Pirate::new()
            .set(hc::Pirate::catchphrase, CATCH)
            .create()
            .on(&tx)
            .await
            .unwrap();
        let before = hc::Parrot::query().count().on(&tx).await.unwrap();
        Graph::of(&pirate)
            .nested(
                rel,
                hc_parrots(r#"{"foo": {"name": "Big Big Love"}}"#),
            )
            .save()
            .on(&tx)
            .await
            .unwrap();
        check(
            "L971/1:assert_equal",
            &(hc::Parrot::query().count().on(&tx).await.unwrap() - before),
        );
    });
}

#[tokio::test]
async fn nested_attributes__test_limit_with_number_exact_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    each_limit!(rel => {
        let pirate = hc::Pirate::new()
            .set(hc::Pirate::catchphrase, CATCH)
            .create()
            .on(&tx)
            .await
            .unwrap();
        let before = hc::Parrot::query().count().on(&tx).await.unwrap();
        Graph::of(&pirate)
            .nested(
                rel,
                hc_parrots(r#"{"foo": {"name": "Lovely Day"}, "bar": {"name": "Blown Away"}}"#),
            )
            .save()
            .on(&tx)
            .await
            .unwrap();
        check(
            "L976/1:assert_equal",
            &(hc::Parrot::query().count().on(&tx).await.unwrap() - before),
        );
    });
}

#[tokio::test]
async fn nested_attributes__test_limit_with_exceeding_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    each_limit!(rel => {
        let pirate = hc::Pirate::new()
            .set(hc::Pirate::catchphrase, CATCH)
            .create()
            .on(&tx)
            .await
            .unwrap();
        // Rails raises on the assignment, `Graph` on `save`, before anything is written.
        let saved = Graph::of(&pirate)
            .nested(
                rel,
                hc_parrots(
                    r#"{"foo": {"name": "Lovely Day"}, "bar": {"name": "Blown Away"}, "car": {"name": "The Happening"}}"#,
                ),
            )
            .save().on(&tx)
            .await;
        check_err("L980", &saved);
    });
}

#[tokio::test]
async fn nested_attributes__test_limit_does_not_count_the_attributes_of_a_single_record_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    each_limit!(rel => {
        let pirate = hc::Pirate::new()
            .set(hc::Pirate::catchphrase, CATCH)
            .create()
            .on(&tx)
            .await
            .unwrap();
        let parrot = pirate
            .assoc(rel)
            .create(hc::Parrot::new().set(hc::Parrot::name, "Polly"))
            .on(&tx)
            .await
            .unwrap();
        // One record's attributes (`id`, `name`, and the `color` and `breed` the params do not
        // carry) are one entry, not four.
        Graph::of(&pirate)
            .nested(
                rel,
                hc_parrots(&format!(
                    r#"{{"id": {}, "name": "New Name", "color": "green", "breed": 1}}"#,
                    parrot.id.get()
                )),
            )
            .save()
            .on(&tx)
            .await
            .unwrap();
        check(
            "L991",
            &hc::Parrot::find(parrot.id).on(&tx).await.unwrap().name,
        );
    });
}

/// What `Graph::save` answered when it failed validation: the attribute of each error, once,
/// in the order they were filed.
fn error_keys(saved: loco_orm::Result<na::Guitar>) -> Vec<Sym> {
    let mut keys: Vec<Sym> = Vec::new();
    if let Err(loco_orm::Error::Validation(errors)) = saved {
        for (name, _) in errors.iter() {
            let key = Sym::new(name);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
    keys
}

#[tokio::test]
async fn nested_attributes__test_index_in_nested_attributes_order_order() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let guitar = na::Guitar::new().create().on(&tx).await.unwrap();
    guitar
        .assoc(na::Guitar::tuning_pegs)
        .create(na::TuningPeg::new().set(na::TuningPeg::pitch, 1.0))
        .on(&tx)
        .await
        .unwrap();
    let peg2 = guitar
        .assoc(na::Guitar::tuning_pegs)
        .create(na::TuningPeg::new().set(na::TuningPeg::pitch, 2.0))
        .on(&tx)
        .await
        .unwrap();
    let pegs =
        |json: String| -> NestedMany<na::TuningPegParams> { serde_json::from_str(&json).unwrap() };
    // `guitar.valid?` with its stored pegs. `Graph::validate` reads nothing, and the rules of a
    // stored record the entries name run once it is read, at the save: the save answers.
    let mut valid = Vec::new();
    for pitch in ["2", "null"] {
        let params = pegs(format!(
            r#"[{{"id": {}, "pitch": {pitch}}}]"#,
            peg2.id.get()
        ));
        let graph = Graph::of(&guitar).nested(na::Guitar::tuning_pegs, params);
        valid.push(graph.save().on(&tx).await);
    }
    check("L1195", &valid[0].is_ok());
    check("L1199", &valid[1].is_err());
    check("L1200", &error_keys(valid.remove(1)));
}

#[tokio::test]
async fn nested_attributes__test_index_unaffected_by_reject_if() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let guitar = na::Guitar::new().create().on(&tx).await.unwrap();
    let pegs: NestedMany<na::TuningPegParams> =
        serde_json::from_str(r#"[{"pitch": 1}, {"pitch": null}]"#).unwrap();
    let failed = Graph::of(&guitar)
        .nested(na::Guitar::tuning_pegs, pegs)
        .save()
        .on(&tx)
        .await;
    let keys = error_keys(failed);
    check("L1213", &!keys.is_empty());
    check("L1214", &keys);
}

#[tokio::test]
async fn nested_attributes__test_extend_affects_nested_attributes() {
    use loco_orm_conformance::ar::assoc::hb::{
        PostTreasuresExtension, SuperPirate, SuperTreasure, SuperTreasureParams,
    };
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let super_pirate = SuperPirate::new()
        .set(SuperPirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `pirate.treasures_attributes = [{ id: nil }]`, built through the extension.
    let params = SuperTreasureParams::build(serde_json::json!({ "id": null }));
    let graph = Graph::of(&super_pirate).nested(SuperPirate::treasures, params);
    let targets = graph.targets(SuperPirate::treasures);
    check("L1233", &targets[0].get(SuperTreasure::name));
}

#[tokio::test]
async fn nested_attributes__test_do_not_allow_assigning_foreign_key_when_reusing_existing_new_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `pirate.build_ship`, then `pirate.ship_attributes = { name:, pirate_id: pirate.id + 1 }`: the
    // built ship takes the name and keeps its own foreign key. A graph gives a record its foreign
    // key when it saves, so the key is read from the stored ship, not from the built one.
    Graph::of(&pirate)
        .has_one(Pirate::ship, Ship::new())
        .nested(
            Pirate::ship,
            ship(format!(
                r#"{{"name": "Ship 1", "pirate_id": {}}}"#,
                pirate.id.get() + 1
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let built = ship_of(&pirate, &tx).await.unwrap();
    check("L146", &built.pirate_id.map(|id| id.get().to_owned()));
}

#[tokio::test]
async fn nested_attributes__test_reuse_already_built_new_record() {
    let _cx = Cx::new(FIXTURES).await;
    // `pirate.build_ship; pirate.ship_attributes = { name: "Ship 1" }`: one ship, the built one.
    let graph = Graph::create(Pirate::new())
        .has_one(Pirate::ship, Ship::new())
        .nested(Pirate::ship, ship(r#"{"name": "Ship 1"}"#));
    let targets = graph.targets(Pirate::ship);
    check_held(
        "L139",
        &["assert_same"],
        targets.len() == 1 && targets[0].get(Ship::name).as_deref() == Some("Ship 1"),
    );
}

// ---- a model that declares its own nested `parrot` ------------------------------------------------

/// `Class.new(Pirate) { accepts_nested_attributes_for :parrot }`: a second model over `pirates`.
#[model(table_name = "pirates")]
#[belongs_to(parrot: hc::Parrot, foreign_key = parrot_id, nested)]
pub struct MeanPirate {
    id: Id<MeanPirate>,
    parrot_id: Option<Id<hc::Parrot>>,
}

impl MeanPirate {
    /// `def parrot_attributes=(attrs) super(attrs.merge(color: "blue")) end`.
    fn blue(params: hc::ParrotParams) -> hc::ParrotParams {
        params.color("blue")
    }
}

#[tokio::test]
async fn nested_attributes__test_allows_class_to_override_setter_and_call_super() {
    let _cx = Cx::new(FIXTURES).await;
    let params: hc::ParrotParams = serde_json::from_str(r#"{"name": "James"}"#).unwrap();
    let graph =
        Graph::create(MeanPirate::new()).nested(MeanPirate::parrot, MeanPirate::blue(params));
    let targets = graph.targets(MeanPirate::parrot);
    let [parrot] = targets.as_slice() else {
        panic!("one parrot is built, got {}", targets.len());
    };
    check("L213", &parrot.get(hc::Parrot::name));
    check("L214", &parrot.get(hc::Parrot::color));
}

#[tokio::test]
async fn nested_attributes__test_accepts_nested_attributes_for_can_be_overridden_in_subclasses() {
    let _cx = Cx::new(FIXTURES).await;
    let params: hc::ParrotParams = serde_json::from_str(r#"{"name": "James"}"#).unwrap();
    let graph = Graph::create(MeanPirate::new()).nested(MeanPirate::parrot, params);
    let targets = graph.targets(MeanPirate::parrot);
    let [parrot] = targets.as_slice() else {
        panic!("one parrot is built, got {}", targets.len());
    };
    check("L225", &parrot.get(hc::Parrot::name));
}

#[tokio::test]
async fn nested_attributes__test_a_model_should_respond_to_underscore_destroy_and_return_if_it_is_marked_for_destruction(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ship_ = Ship::new()
        .set(Ship::name, "Nights Dirty Lightning")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The flag is on the record's place in a graph, not on the stored value.
    let plain = Graph::create(Pirate::new()).has_one(Pirate::ship, Graph::of(&ship_));
    check(
        "L93",
        &plain.targets(Pirate::ship)[0].marked_for_destruction(),
    );
    let marked = Graph::create(Pirate::new())
        .has_one(Pirate::ship, Graph::of(&ship_).mark_for_destruction());
    check(
        "L95",
        &marked.targets(Pirate::ship)[0].marked_for_destruction(),
    );
}

// ---- `assert_respond_to @pirate, :ship_attributes=` ------------------------------------------------------------------
// The writer is `Graph::nested(Rel, params)`, which compiles only for a relation that accepts nested
// attributes. What it was given is written by `save`, so the answer is what the database holds after it.

#[tokio::test]
async fn nested_attributes__test_should_define_an_attribute_writer_method_for_the_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (pirate, ship_) = pirate_with_ship(&tx).await;
    Graph::of(&pirate)
        .nested(
            Pirate::ship,
            ship(format!(
                r#"{{"id": {}, "name": "Mayflower"}}"#,
                ship_.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let written = ship_of(&pirate, &tx).await.unwrap();
    check(
        "L266",
        &(written.id == ship_.id && written.name.as_deref() == Some("Mayflower")),
    );
}

#[tokio::test]
async fn nested_attributes__test_should_define_an_attribute_writer_method_for_the_association_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (ship_, pirate) = ship_with_pirate(&tx).await;
    Graph::of(&ship_)
        .nested(
            Ship::pirate,
            pirate_p(format!(
                r#"{{"id": {}, "catchphrase": "Arr"}}"#,
                pirate.id.get()
            )),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let written = Pirate::find(pirate.id).on(&tx).await.unwrap();
    check("L467", &(written.catchphrase.as_deref() == Some("Arr")));
}

#[tokio::test]
async fn nested_attributes__test_should_define_an_attribute_writer_method_for_the_association_3() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `TestNestedAttributesOnAHasManyAssociation`: `birds_attributes=`.
    let (pirate, _, _) = pirate_with_birds(&tx).await;
    Graph::of(&pirate)
        .nested(Pirate::birds, birds(r#"[{"name": "Polly"}]"#))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let has_many = bird_names(&pirate, &tx).await.contains(&"Polly".to_owned());
    // `TestNestedAttributesOnAHasAndBelongsToManyAssociation`: `parrots_attributes=`.
    let pirate = hc_pirate_with_parrots(&tx).await;
    Graph::of(&pirate)
        .nested(hc::Pirate::parrots, hc_parrots(r#"[{"name": "Polly"}]"#))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let habtm = pirate
        .related(hc::Pirate::parrots)
        .filter(hc::Parrot::name.eq("Polly"))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L644", &(has_many && habtm));
}
