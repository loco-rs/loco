//! `autosave_association_test.rb` (unit A2, D114).
//!
//! `pirate.ship.name = ..; pirate.save` is a `Graph`: `Graph::of(&pirate).has_one(Pirate::ship,
//! Graph::update(ship.clone().change().name(..))).save(&tx)`; `pirate.birds.build(..)` is a create
//! shape attached with `has_many`; `mark_for_destruction` is `Destroy(record)`. Nothing is
//! loaded implicitly, so a row whose point is that no query runs is `na`. Whole-record
//! values carry sequence ids and are not compared: the port checks the scalar lines.
use crate::habtm::{each_habtm_class, renamed_parrots, CANCEL as CANCEL_PARROT};
use loco_orm::error::ErrorKind;
use loco_orm_conformance::ar::assoc::a2::*;
use loco_orm_conformance::oracle::{check_held, known_gap, use_class, Dialect};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["companies", "accounts"];

const CATCH: &str = "Don' botharrr talkin' like one, savvy?";

/// `Pirate.create(catchphrase: ..)` and `@pirate.create_ship(name: ..)`.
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

/// `Ship.create(name: ..)` and `@ship.create_pirate(catchphrase: ..)`.
async fn ship_with_pirate(tx: &Transaction<'_>) -> (Ship, Pirate) {
    let ship = Ship::new()
        .set(Ship::name, "Nights Dirty Lightning")
        .create()
        .on(tx)
        .await
        .unwrap();
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(tx)
        .await
        .unwrap();
    let ship = Graph::update(ship.clone().change().set(Ship::pirate_id, pirate.id))
        .save()
        .on(tx)
        .await
        .unwrap();
    (ship, pirate)
}

/// How many `DELETE` statements `sql` holds.
fn deletes(sql: &loco_orm_conformance::sql::Sql) -> usize {
    sql.statements
        .iter()
        .filter(|s| s.starts_with("DELETE"))
        .count()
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

// ---- default has_one -------------------------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_should_save_parent_but_not_invalid_child() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let graph = Graph::create(Firm::new().set(Firm::name, "GlobalMegaCorp"))
        .has_one(Firm::plain_account, Account::new());
    check("L194", &graph.validate().is_ok());
    check("L197", &Graph::create(Account::new()).validate().is_err());
    check("L199", &graph.save().on(&tx).await.is_ok());
    // `account_using_primary_key` stays unsaved: the invalid record is left out.
    check(
        "L200",
        &(Account::query().count().on(&tx).await.unwrap() == 6),
    );
}

#[tokio::test]
async fn autosave_association__test_save_fails_for_invalid_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    check("L205", &Graph::of(&firm).validate().is_ok());
    let graph = || Graph::of(&firm).has_one(Firm::account, Account::new());
    check("L209", &Graph::create(Account::new()).validate().is_err());
    check("L210", &graph().validate().is_err());
    check("L211", &graph().save().on(&tx).await.is_ok());
    let errors = graph().validate().unwrap_err();
    check(
        "L212",
        &errors
            .on_relation(Firm::account)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
}

#[tokio::test]
async fn autosave_association__test_save_succeeds_for_invalid_has_one_with_validate_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    check("L217", &Graph::of(&firm).validate().is_ok());
    let graph = || Graph::of(&firm).has_one(Firm::unvalidated_account, Account::new());
    check("L221", &Graph::create(Account::new()).validate().is_err());
    check("L222", &graph().validate().is_ok());
    check("L223", &graph().save().on(&tx).await.is_ok());
}

#[tokio::test]
async fn autosave_association__test_build_before_child_saved() {
    if known_gap(Dialect::Sqlite, "graph-has-one-replaces")
        || known_gap(Dialect::Postgres, "graph-has-one-replaces")
    {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let built = || Account::query().filter(Account::credit_limit.eq(1000));
    // Not stored before the save.
    check("L231", &(built().count().on(&tx).await.unwrap() == 0));
    let saved = Graph::of(&firm)
        .has_one(
            Firm::account,
            Account::new().set(Account::credit_limit, 1000),
        )
        .save()
        .on(&tx)
        .await;
    check("L232", &saved.is_ok());
    // `assert_equal account, firm.account`: the built account replaced the old one.
    let account = firm.related(Firm::account).first().on(&tx).await.unwrap();
    check_held(
        "L233",
        &["assert_equal"],
        account.is_some_and(|a| a.credit_limit == Some(1000)),
    );
    check("L234", &(built().count().on(&tx).await.unwrap() == 1));
}

#[tokio::test]
async fn autosave_association__test_build_before_either_saved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let graph = Graph::create(Firm::new().set(Firm::name, "GlobalMegaCorp")).has_one(
        Firm::account,
        Account::new().set(Account::credit_limit, 1000),
    );
    // `firm.account` is the built account before the save.
    let held = graph.targets(Firm::account);
    check_held(
        "L241",
        &["assert_equal"],
        held.len() == 1 && held[0].new_record() && held[0].get(Account::credit_limit) == Some(1000),
    );
    check(
        "L242",
        &(Account::query()
            .filter(Account::credit_limit.eq(1000))
            .count()
            .on(&tx)
            .await
            .unwrap()
            == 0),
    );
    let saved = graph.save().on(&tx).await;
    check("L243", &saved.is_ok());
    let account = saved
        .unwrap()
        .related(Firm::account)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L244",
        &["assert_equal"],
        account.is_some_and(|a| a.credit_limit == Some(1000)),
    );
    check(
        "L245",
        &(Account::query()
            .filter(Account::credit_limit.eq(1000))
            .count()
            .on(&tx)
            .await
            .unwrap()
            == 1),
    );
}

// ---- destroy as part of autosave -------------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_should_destroy_a_child_association_as_part_of_the_save_transaction_if_it_was_marked_for_destruction(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let held = Graph::of(&pirate).has_one(Pirate::ship, Graph::of(&ship));
    check(
        "L1213",
        &!held.targets(Pirate::ship)[0].marked_for_destruction(),
    );
    let marked = Graph::of(&pirate).has_one(Pirate::ship, Destroy(ship.clone()));
    check(
        "L1218",
        &marked.targets(Pirate::ship)[0].marked_for_destruction(),
    );
    check_held(
        "L1219",
        &["assert"],
        Ship::find(ship.id).on(&tx).await.is_ok(),
    );
    marked.save().on(&tx).await.unwrap();
    check(
        "L1222",
        &pirate
            .related(Pirate::ship)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(|_| 1_i64),
    );
    check(
        "L1223",
        &Ship::find(ship.id).on(&tx).await.ok().map(|_| 1_i64),
    );
}

#[tokio::test]
async fn autosave_association__test_should_skip_validation_on_a_child_association_if_marked_for_destruction(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let blank = || Graph::update(ship.clone().change().set(Ship::name, ""));
    check(
        "L1228",
        &Graph::of(&pirate)
            .has_one(Pirate::ship, blank())
            .validate()
            .is_err(),
    );
    // The ship is still blank when it is marked: validated, it would stop the save.
    let before = Ship::query().count().on(&tx).await.unwrap();
    let saved = Graph::of(&pirate)
        .has_one(Pirate::ship, blank().mark_for_destruction())
        .save()
        .on(&tx)
        .await;
    check("L1231", &i64::from(saved.is_err()));
    check(
        "L1232",
        &(Ship::query().count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn autosave_association__test_a_child_marked_for_destruction_should_not_be_destroyed_twice() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    // The first save destroys the row, the second one sends no `DELETE`.
    let destroy = Graph::of(&pirate).has_one(Pirate::ship, Destroy(ship.clone()));
    let (first, sql) = capture(destroy.save().on(&tx)).await;
    check("L1238", &(first.is_ok() && deletes(&sql) == 1));
    let pirate = first.unwrap();
    let (second, sql) = capture(Graph::of(&pirate).save().on(&tx)).await;
    check("L1242", &(second.is_ok() && deletes(&sql) == 0));
}

#[tokio::test]
async fn autosave_association__test_should_save_changed_has_one_changed_object_if_child_is_saved() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let saved = Graph::of(&pirate)
        .has_one(
            Pirate::ship,
            Graph::update(ship.clone().change().set(Ship::name, "NewName")),
        )
        .save()
        .on(&tx)
        .await;
    check("L1264", &saved.is_ok());
    check("L1265", &Ship::find(ship.id).on(&tx).await.unwrap().name);
}

#[tokio::test]
async fn autosave_association__test_should_not_save_changed_has_one_unchanged_object_if_child_is_saved(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    // The unchanged ship is attached, as Rails holds it loaded.
    let held = Graph::of(&pirate).has_one(Pirate::ship, Graph::of(&ship));
    let (saved, sql) = capture(held.save().on(&tx)).await;
    check("L1270", &saved.is_ok());
    check(
        "L1269",
        &(sql
            .statements
            .iter()
            .filter(|s| s.contains("\"ships\""))
            .count()),
    );
}

#[tokio::test]
async fn autosave_association__test_should_destroy_a_parent_association_as_part_of_the_save_transaction_if_it_was_marked_for_destruction(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    let held = Graph::of(&ship).belongs_to(Ship::pirate, Graph::of(&pirate));
    check(
        "L1276",
        &!held.targets(Ship::pirate)[0].marked_for_destruction(),
    );
    let marked = Graph::of(&ship).belongs_to(Ship::pirate, Destroy(pirate.clone()));
    check(
        "L1281",
        &marked.targets(Ship::pirate)[0].marked_for_destruction(),
    );
    check_held(
        "L1282",
        &["assert"],
        Pirate::find(pirate.id).on(&tx).await.is_ok(),
    );
    marked.save().on(&tx).await.unwrap();
    check(
        "L1285",
        &Ship::find(ship.id)
            .on(&tx)
            .await
            .unwrap()
            .pirate_id
            .map(|_| 1_i64),
    );
    check(
        "L1286",
        &Pirate::find(pirate.id).on(&tx).await.ok().map(|_| 1_i64),
    );
}

#[tokio::test]
async fn autosave_association__test_should_skip_validation_on_a_parent_association_if_marked_for_destruction(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    let blank = || Graph::update(pirate.clone().change().set(Pirate::catchphrase, ""));
    check(
        "L1303",
        &Graph::of(&ship)
            .belongs_to(Ship::pirate, blank())
            .validate()
            .is_err(),
    );
    // The pirate is still blank when it is marked: validated, it would stop the save.
    let before = Pirate::query().count().on(&tx).await.unwrap();
    let saved = Graph::of(&ship)
        .belongs_to(Ship::pirate, blank().mark_for_destruction())
        .save()
        .on(&tx)
        .await;
    check("L1306", &i64::from(saved.is_err()));
    check(
        "L1307",
        &(Pirate::query().count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn autosave_association__test_a_parent_marked_for_destruction_should_not_be_destroyed_twice()
{
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    // The first save destroys the row, the second one sends no `DELETE`.
    let destroy = Graph::of(&ship).belongs_to(Ship::pirate, Destroy(pirate.clone()));
    let (first, sql) = capture(destroy.save().on(&tx)).await;
    check("L1313", &(first.is_ok() && deletes(&sql) == 1));
    let ship = first.unwrap();
    let (second, sql) = capture(Graph::of(&ship).save().on(&tx)).await;
    check("L1317", &(second.is_ok() && deletes(&sql) == 0));
}

#[tokio::test]
async fn autosave_association__test_should_destroy_has_many_as_part_of_the_save_transaction_if_they_were_marked_for_destruction(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _) = pirate_with_ship(&tx).await;
    let mut birds = Vec::new();
    for i in 0..2 {
        let name = format!("birds_{i}");
        birds.push(
            pirate
                .assoc(Pirate::birds)
                .create(Bird::new().set(Bird::name, name.as_str()))
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    let held = Graph::of(&pirate)
        .has_many(Pirate::birds, Graph::of(&birds[0]))
        .has_many(Pirate::birds, Graph::of(&birds[1]));
    check(
        "L1348",
        &held
            .targets(Pirate::birds)
            .iter()
            .any(|b| b.marked_for_destruction()),
    );
    let marked = Graph::of(&pirate)
        .has_many(Pirate::birds, Destroy(birds[0].clone()))
        .has_many(Pirate::birds, Destroy(birds[1].clone()));
    let targets = marked.targets(Pirate::birds);
    check(
        "L1354",
        &(targets.len() == 2 && targets.iter().all(|b| b.marked_for_destruction())),
    );
    for bird in &birds {
        check_held(
            "L1355",
            &["assert"],
            Bird::find(bird.id).on(&tx).await.is_ok(),
        );
    }
    marked.save().on(&tx).await.unwrap();
    let left = pirate.related(Pirate::birds).all().on(&tx).await.unwrap();
    check_held("L1358", &["assert_empty"], left.is_empty());
    check(
        "L1359#0",
        &Bird::find(birds[0].id).on(&tx).await.ok().map(|_| 1_i64),
    );
    check(
        "L1359#1",
        &Bird::find(birds[1].id).on(&tx).await.ok().map(|_| 1_i64),
    );
}

#[tokio::test]
async fn autosave_association__test_should_skip_validation_on_has_many_if_marked_for_destruction() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _) = pirate_with_ship(&tx).await;
    let mut birds = Vec::new();
    for i in 0..2 {
        let name = format!("birds_{i}");
        birds.push(
            pirate
                .assoc(Pirate::birds)
                .create(Bird::new().set(Bird::name, name.as_str()))
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    let blank = |b: &Bird| Graph::update(b.clone().change().set(Bird::name, ""));
    check(
        "L1373",
        &Graph::of(&pirate)
            .has_many(Pirate::birds, blank(&birds[0]))
            .has_many(Pirate::birds, blank(&birds[1]))
            .validate()
            .is_err(),
    );
    // The birds are still blank when they are marked: validated, either would stop the save.
    let before = Bird::query().count().on(&tx).await.unwrap();
    let saved = Graph::of(&pirate)
        .has_many(Pirate::birds, blank(&birds[0]).mark_for_destruction())
        .has_many(Pirate::birds, blank(&birds[1]).mark_for_destruction())
        .save()
        .on(&tx)
        .await;
    let validated = |at: usize| match &saved {
        Err(Error::Validation(errors)) => errors
            .on_assoc(Pirate::birds, Bird::name)
            .count()
            .saturating_sub(at),
        _ => 0,
    };
    check("L1377", &validated(0));
    check("L1378", &validated(1));
    check(
        "L1379",
        &(Bird::query().count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn autosave_association__test_when_new_record_a_child_marked_for_destruction_should_not_affect_other_records_from_saving(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `@ship.build_pirate` (new), with three built birds, the middle one marked.
    let ship = Ship::new()
        .set(Ship::name, "Nights Dirty Lightning")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bird = |i: usize| Bird::new().set(Bird::name, format!("birds_{i}"));
    let pirate = Graph::create(Pirate::new().set(
        Pirate::catchphrase,
        "Arr' now I shall keep me eye on you matey!",
    ))
    .has_many(Pirate::birds, bird(0))
    .has_many(Pirate::birds, Graph::create(bird(1)).mark_for_destruction())
    .has_many(Pirate::birds, bird(2));
    let ship = Graph::of(&ship)
        .belongs_to(Ship::pirate, pirate)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let pirate = ship.related(Ship::pirate).first().on(&tx).await.unwrap();
    let names = bird_names(&pirate.expect("the built pirate"), &tx).await;
    check(
        "L1430",
        &names.iter().filter(|name| *name != "birds_1").count(),
    );
}

// ---- has_one, autosave ----------------------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_should_still_work_without_an_associated_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    ship.destroy().on(&tx).await.unwrap();
    let pirate = Graph::update(pirate.clone().change().set(Pirate::catchphrase, "Arr"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1680",
        &Pirate::find(pirate.id).on(&tx).await.unwrap().catchphrase,
    );
}

#[tokio::test]
async fn autosave_association__test_should_automatically_save_the_associated_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    Graph::of(&pirate)
        .has_one(
            Pirate::ship,
            Graph::update(ship.clone().change().set(Ship::name, "The Vile Serpent")),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1686",
        &pirate
            .related(Pirate::ship)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap()
            .name,
    );
}

#[tokio::test]
async fn autosave_association__test_should_automatically_save_bang_the_associated_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    Graph::of(&pirate)
        .has_one(
            Pirate::ship,
            Graph::update(ship.clone().change().set(Ship::name, "The Vile Serpent")),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1702",
        &pirate
            .related(Pirate::ship)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap()
            .name,
    );
}

#[tokio::test]
async fn autosave_association__test_should_automatically_save_bang_the_associated_model_if_it_sets_the_inverse_record(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `ship.pirate = pirate`, both new: the link is set on the ship.
    let ship = Graph::create(Ship::new().set(Ship::name, "Black Pearl"))
        .belongs_to(
            Ship::pirate,
            Pirate::new().set(Pirate::catchphrase, "Savvy?"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let pirate = ship
        .related(Ship::pirate)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1710",
        &pirate
            .related(Pirate::ship)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap()
            .name,
    );
}

#[tokio::test]
async fn autosave_association__test_should_automatically_validate_the_associated_model() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let graph = Graph::of(&pirate).has_one(
        Pirate::ship,
        Graph::update(ship.change().set(Ship::name, "")),
    );
    check("L1715", &graph.validate().is_err());
    let errors = graph.validate().unwrap_err();
    check(
        "L1716",
        &(errors.on_assoc(Pirate::ship, Ship::name).count() > 0),
    );
}

#[tokio::test]
async fn autosave_association__test_should_merge_errors_on_the_associated_models_onto_the_parent_even_if_it_is_not_valid(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let graph = Graph::update(pirate.change().set(Pirate::catchphrase, None::<String>)).has_one(
        Pirate::ship,
        Graph::update(ship.change().set(Ship::name, None::<String>)),
    );
    let errors = graph.validate().unwrap_err();
    check("L1722", &(!errors.is_empty()));
    check(
        "L1723",
        &(errors.on_assoc(Pirate::ship, Ship::name).count() > 0),
    );
    check("L1724", &(errors.on(Pirate::catchphrase).count() > 0));
}

#[tokio::test]
async fn autosave_association__test_should_still_allow_to_bypass_validations_on_the_associated_model(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    Graph::update(pirate.clone().change().set(Pirate::catchphrase, ""))
        .has_one(
            Pirate::ship,
            Graph::update(ship.clone().change().set(Ship::name, "")),
        )
        .skip_validation()
        .save()
        .on(&tx)
        .await
        .unwrap();
    let pair = vec![
        Pirate::find(pirate.id)
            .on(&tx)
            .await
            .unwrap()
            .catchphrase
            .unwrap_or_default(),
        Ship::find(ship.id)
            .on(&tx)
            .await
            .unwrap()
            .name
            .unwrap_or_default(),
    ];
    check("L1744", &pair);
}

#[tokio::test]
async fn autosave_association__test_should_still_raise_an_activerecordrecord_invalid_exception_if_we_want_that(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let saved = Graph::of(&pirate)
        .has_one(
            Pirate::ship,
            Graph::update(ship.clone().change().set(Ship::name, "")),
        )
        .save()
        .on(&tx)
        .await;
    check_err("L1761", &saved);
}

#[tokio::test]
async fn autosave_association__test_mark_for_destruction_is_ignored_without_autosave_true() {
    if known_gap(Dialect::Sqlite, "mark-without-autosave")
        || known_gap(Dialect::Postgres, "mark-without-autosave")
    {
        return;
    }
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // `ShipWithoutNestedAttributes` has no autosave on `parts`: a built part marked for
    // destruction is still an invalid new record.
    let graph = Graph::create(Ship::new().set(Ship::name, "The Black Flag")).has_many(
        Ship::plain_parts,
        Graph::create(ShipPart::new()).mark_for_destruction(),
    );
    check("L1804", &graph.validate().is_err());
}

// ---- belongs_to, autosave --------------------------------------------------------------------

#[tokio::test]
async fn autosave_association__test_should_still_work_without_an_associated_model_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    pirate.destroy().on(&tx).await.unwrap();
    let ship = Ship::find(ship.id).on(&tx).await.unwrap();
    Graph::update(ship.clone().change().set(Ship::name, "The Vile Serpent"))
        .save()
        .on(&tx)
        .await
        .unwrap();
    check("L1925", &Ship::find(ship.id).on(&tx).await.unwrap().name);
}

#[tokio::test]
async fn autosave_association__test_should_automatically_save_the_associated_model_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    Graph::of(&ship)
        .belongs_to(
            Ship::pirate,
            Graph::update(pirate.clone().change().set(Pirate::catchphrase, "Arr")),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1931",
        &Pirate::find(pirate.id).on(&tx).await.unwrap().catchphrase,
    );
}

#[tokio::test]
async fn autosave_association__test_should_automatically_save_bang_the_associated_model_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    Graph::of(&ship)
        .belongs_to(
            Ship::pirate,
            Graph::update(pirate.clone().change().set(Pirate::catchphrase, "Arr")),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1937",
        &Pirate::find(pirate.id).on(&tx).await.unwrap().catchphrase,
    );
}

#[tokio::test]
async fn autosave_association__test_should_automatically_validate_the_associated_model_2() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    let graph = Graph::of(&ship).belongs_to(
        Ship::pirate,
        Graph::update(pirate.change().set(Pirate::catchphrase, "")),
    );
    check("L1942", &graph.validate().is_err());
    let errors = graph.validate().unwrap_err();
    check(
        "L1943",
        &(errors.on_assoc(Ship::pirate, Pirate::catchphrase).count() > 0),
    );
}

#[tokio::test]
async fn autosave_association__test_should_merge_errors_on_the_associated_model_onto_the_parent_even_if_it_is_not_valid(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    let graph = Graph::update(ship.change().set(Ship::name, None::<String>)).belongs_to(
        Ship::pirate,
        Graph::update(pirate.change().set(Pirate::catchphrase, None::<String>)),
    );
    let errors = graph.validate().unwrap_err();
    check("L1949", &(!errors.is_empty()));
    check("L1950", &(errors.on(Ship::name).count() > 0));
    check(
        "L1951",
        &(errors.on_assoc(Ship::pirate, Pirate::catchphrase).count() > 0),
    );
}

#[tokio::test]
async fn autosave_association__test_should_still_allow_to_bypass_validations_on_the_associated_model_2(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    Graph::update(ship.clone().change().set(Ship::name, ""))
        .belongs_to(
            Ship::pirate,
            Graph::update(pirate.clone().change().set(Pirate::catchphrase, "")),
        )
        .skip_validation()
        .save()
        .on(&tx)
        .await
        .unwrap();
    let pair = vec![
        Ship::find(ship.id)
            .on(&tx)
            .await
            .unwrap()
            .name
            .unwrap_or_default(),
        Pirate::find(pirate.id)
            .on(&tx)
            .await
            .unwrap()
            .catchphrase
            .unwrap_or_default(),
    ];
    check("L1958", &pair);
}

#[tokio::test]
async fn autosave_association__test_should_still_raise_an_activerecordrecord_invalid_exception_if_we_want_that_2(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (ship, pirate) = ship_with_pirate(&tx).await;
    let saved = Graph::of(&ship)
        .belongs_to(
            Ship::pirate,
            Graph::update(pirate.clone().change().set(Pirate::catchphrase, "")),
        )
        .save()
        .on(&tx)
        .await;
    check_err("L1963", &saved);
}

#[tokio::test]
async fn autosave_association__test_should_save_if_previously_saved() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let ship = Graph::create(Ship::new().set(Ship::name, "Nights Dirty Lightning"))
        .belongs_to(
            Ship::pirate,
            Pirate::new().set(Pirate::catchphrase, "Arrrr"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    // `ship.create_pirate(..)`: a second pirate replaces the first.
    let (ship, _) = ship
        .assoc(Ship::pirate)
        .create(Pirate::new().set(Pirate::catchphrase, "Savvy?"))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2012",
        &Pirate::find(ship.pirate_id.unwrap())
            .on(&tx)
            .await
            .unwrap()
            .catchphrase
            .unwrap(),
    );
}

// ---- has_many, autosave ---------------------------------------------------------------------

async fn pirate_with_birds(tx: &Transaction<'_>) -> (Pirate, Vec<Bird>) {
    let pirate = Pirate::new()
        .set(Pirate::catchphrase, CATCH)
        .create()
        .on(tx)
        .await
        .unwrap();
    let mut birds = Vec::new();
    for name in ["Posideons Killer", "Killer bandita Dionne"] {
        birds.push(
            pirate
                .assoc(Pirate::birds)
                .create(Bird::new().set(Bird::name, name))
                .on(tx)
                .await
                .unwrap(),
        );
    }
    (pirate, birds)
}

macro_rules! renamed {
    ($pirate:expr, $birds:expr, $names:expr) => {
        Graph::of($pirate)
            .has_many(
                Pirate::birds,
                Graph::update($birds[0].clone().change().set(Bird::name, $names[0])),
            )
            .has_many(
                Pirate::birds,
                Graph::update($birds[1].clone().change().set(Bird::name, $names[1])),
            )
    };
}

#[tokio::test]
async fn autosave_association__test_should_automatically_save_the_associated_models() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_birds(&tx).await;
    renamed!(&pirate, birds, ["Grace OMalley", "Privateers Greed"])
        .save()
        .on(&tx)
        .await
        .unwrap();
    let mut names = bird_names(&pirate, &tx).await;
    names.sort();
    check("L2022", &names);
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, parrots) = <$Pirate>::with_parrots(&tx).await;
            renamed_parrots!(
                &pirate,
                parrots,
                $Parrot,
                $rel,
                ["Grace OMalley", "Privateers Greed"]
            )
            .save()
            .on(&tx)
            .await
            .unwrap();
            let stored = pirate.stored(&tx).await.1;
            let mut names: Vec<_> = stored.into_iter().filter_map(|p| p.name).collect();
            names.sort();
            check("L2022", &names);
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_should_automatically_save_bang_the_associated_models() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_birds(&tx).await;
    renamed!(&pirate, birds, ["Grace OMalley", "Privateers Greed"])
        .save()
        .on(&tx)
        .await
        .unwrap();
    let mut names = bird_names(&pirate, &tx).await;
    names.sort();
    check("L2030", &names);
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, parrots) = <$Pirate>::with_parrots(&tx).await;
            renamed_parrots!(
                &pirate,
                parrots,
                $Parrot,
                $rel,
                ["Grace OMalley", "Privateers Greed"]
            )
            .save()
            .on(&tx)
            .await
            .unwrap();
            let stored = pirate.stored(&tx).await.1;
            let mut names: Vec<_> = stored.into_iter().filter_map(|p| p.name).collect();
            names.sort();
            check("L2030", &names);
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_should_automatically_validate_the_associated_models() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_birds(&tx).await;
    let graph = renamed!(&pirate, birds, ["", ""]);
    check("L2054", &graph.validate().is_err());
    let errors = graph.validate().unwrap_err();
    check(
        "L2055",
        &errors
            .on_assoc(Pirate::birds, Bird::name)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    check(
        "L2056",
        &errors
            .on_relation(Pirate::birds)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, parrots) = <$Pirate>::with_parrots(&tx).await;
            let invalid = renamed_parrots!(&pirate, parrots, $Parrot, $rel, ["", ""]).validate();
            check("L2054", &invalid.is_err());
            let errors = invalid.unwrap_err();
            check(
                "L2055",
                &errors
                    .on_assoc($rel, <$Parrot>::name)
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            );
            check(
                "L2056",
                &errors
                    .on_relation($rel)
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            );
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_should_not_use_default_invalid_error_on_associated_models() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _) = pirate_with_birds(&tx).await;
    // Only the built bird is invalid.
    let invalid = Graph::of(&pirate)
        .has_many(Pirate::birds, Bird::new().set(Bird::name, ""))
        .validate();
    check("L2062", &invalid.is_err());
    let errors = invalid.unwrap_err();
    check(
        "L2063",
        &errors
            .on_assoc(Pirate::birds, Bird::name)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    check(
        "L2064",
        &errors
            .on_relation(Pirate::birds)
            .map(str::to_owned)
            .collect::<Vec<_>>(),
    );
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, _) = <$Pirate>::with_parrots(&tx).await;
            let invalid = Graph::of(&pirate)
                .habtm($rel, <$Parrot>::new().set(<$Parrot>::name, ""))
                .validate();
            check("L2062", &invalid.is_err());
            let errors = invalid.unwrap_err();
            check(
                "L2063",
                &errors
                    .on_assoc($rel, <$Parrot>::name)
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            );
            check(
                "L2064",
                &errors
                    .on_relation($rel)
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            );
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_should_allow_to_bypass_validations_on_the_associated_models_on_update(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_birds(&tx).await;
    let saved = Graph::update(pirate.clone().change().set(Pirate::catchphrase, ""))
        .has_many(
            Pirate::birds,
            Graph::update(birds[0].clone().change().set(Bird::name, "")),
        )
        .has_many(
            Pirate::birds,
            Graph::update(birds[1].clone().change().set(Bird::name, "")),
        )
        .skip_validation()
        .save()
        .on(&tx)
        .await;
    check("L2095", &saved.is_ok());
    let names = bird_names(&pirate, &tx).await;
    check(
        "L2096",
        &[
            Pirate::find(pirate.id)
                .on(&tx)
                .await
                .unwrap()
                .catchphrase
                .unwrap(),
            names[0].clone(),
            names[1].clone(),
        ],
    );
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, parrots) = <$Pirate>::with_parrots(&tx).await;
            let graph = Graph::update(pirate.clone().change().set(<$Pirate>::catchphrase, ""))
                .habtm_loaded(
                    $rel,
                    Graph::update(parrots[0].clone().change().set(<$Parrot>::name, "")),
                )
                .habtm_loaded(
                    $rel,
                    Graph::update(parrots[1].clone().change().set(<$Parrot>::name, "")),
                );
            let saved = graph.skip_validation().save().on(&tx).await;
            check("L2095", &saved.is_ok());
            let (catchphrase, stored) = pirate.stored(&tx).await;
            let mut values = vec![catchphrase];
            values.extend(stored.into_iter().filter_map(|p| p.name));
            check("L2096", &values);
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_should_validation_the_associated_models_on_create() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _) = pirate_with_birds(&tx).await;
    let before = Bird::query().count().on(&tx).await.unwrap();
    let saved = Graph::of(&pirate)
        .has_many(Pirate::birds, Bird::new())
        .has_many(Pirate::birds, Bird::new())
        .save()
        .on(&tx)
        .await;
    saved.unwrap_err();
    check(
        "L2104",
        &(Bird::query().count().on(&tx).await.unwrap() - before),
    );
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, _) = <$Pirate>::with_parrots(&tx).await;
            let before = <$Parrot>::query().count().on(&tx).await.unwrap();
            let saved = Graph::of(&pirate)
                .habtm($rel, <$Parrot>::new())
                .habtm($rel, <$Parrot>::new())
                .save()
                .on(&tx)
                .await;
            check(
                "L2104",
                &(<$Parrot>::query().count().on(&tx).await.unwrap() - before),
            );
            saved.unwrap_err();
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_should_allow_to_bypass_validations_on_the_associated_models_on_create(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, _) = pirate_with_birds(&tx).await;
    let before = Bird::query().count().on(&tx).await.unwrap();
    Graph::of(&pirate)
        .has_many(Pirate::birds, Bird::new())
        .has_many(Pirate::birds, Bird::new())
        .skip_validation()
        .save()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2111",
        &(Bird::query().count().on(&tx).await.unwrap() - before),
    );
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, _) = <$Pirate>::with_parrots(&tx).await;
            let before = <$Parrot>::query().count().on(&tx).await.unwrap();
            let saved = Graph::of(&pirate)
                .habtm($rel, <$Parrot>::new())
                .habtm($rel, <$Parrot>::new())
                .skip_validation()
                .save()
                .on(&tx)
                .await;
            check(
                "L2111",
                &(<$Parrot>::query().count().on(&tx).await.unwrap() - before),
            );
            saved.unwrap();
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_should_still_raise_an_activerecordrecord_invalid_exception_if_we_want_that_3(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_birds(&tx).await;
    use_class("AssociationOnAHasManyAssociation");
    let saved = renamed!(&pirate, birds, ["", ""]).save().on(&tx).await;
    check_err("L2158", &saved);
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, parrots) = <$Pirate>::with_parrots(&tx).await;
            let saved = renamed_parrots!(&pirate, parrots, $Parrot, $rel, ["", ""])
                .save()
                .on(&tx)
                .await;
            check_err("L2158", &saved);
        }};
    }
    each_habtm_class!(habtm);
}

#[allow(dead_code)]
fn unused(_: ErrorKind) {}

#[tokio::test]
async fn autosave_association__test_a_child_marked_for_destruction_should_not_be_destroyed_twice_while_saving_has_many(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, birds) = pirate_with_birds(&tx).await;
    // The first save destroys the row, the second one sends no `DELETE`.
    let destroy = Graph::of(&pirate).has_many(Pirate::birds, Destroy(birds[0].clone()));
    let (first, sql) = capture(destroy.save().on(&tx)).await;
    let pirate = first.expect("saved");
    // L1402-L1404 (`assert_not_called(bird, :destroy) { save }`) are not reached in Rails, where the saved
    // target is empty; the port sends the second save all the same.
    let (second, again) = capture(Graph::of(&pirate).save().on(&tx)).await;
    check(
        "L1398",
        &(deletes(&sql) == 1 && second.is_ok() && deletes(&again) == 0),
    );
}

#[tokio::test]
async fn autosave_association__test_should_allow_to_bypass_validations_on_associated_models_at_any_depth(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (pirate, ship) = pirate_with_ship(&tx).await;
    let mut parts = Vec::new();
    for i in 0..2 {
        let name = format!("part {i}");
        parts.push(
            ship.assoc(Ship::parts)
                .create(ShipPart::new().set(ShipPart::name, name.as_str()))
                .on(&tx)
                .await
                .unwrap(),
        );
    }
    // Three levels: pirate, ship, parts; `save(validate: false)` reaches all of them.
    let ship_graph = Graph::update(ship.clone().change().set(Ship::name, ""))
        .has_many(
            Ship::parts,
            Graph::update(parts[0].clone().change().set(ShipPart::name, "")),
        )
        .has_many(
            Ship::parts,
            Graph::update(parts[1].clone().change().set(ShipPart::name, "")),
        );
    Graph::update(pirate.clone().change().set(Pirate::catchphrase, ""))
        .has_one(Pirate::ship, ship_graph)
        .skip_validation()
        .save()
        .on(&tx)
        .await
        .unwrap();
    let mut values = vec![
        Pirate::find(pirate.id)
            .on(&tx)
            .await
            .unwrap()
            .catchphrase
            .unwrap_or_default(),
        Ship::find(ship.id)
            .on(&tx)
            .await
            .unwrap()
            .name
            .unwrap_or_default(),
    ];
    for part in &parts {
        values.push(
            ShipPart::find(part.id)
                .on(&tx)
                .await
                .unwrap()
                .name
                .unwrap_or_default(),
        );
    }
    check("L1756", &values);
}

// ---- callbacks on the graph (unit A3, D127) ----------------------------------------------------
//
// A chain callback on a child runs as the graph saves it; a halt (`throw :abort`, an `Err`) fails
// the whole graph, which is one transaction. `cancel_save_from_callback = true` is the value
// `"cancel"` in the record's name (`ar::assoc::a3::CANCEL`).

use loco_orm_conformance::ar::assoc::a3::{
    take_iris, CancelBird, CancelPirate, CancelShip, Eye, Iris, CANCEL,
};

#[tokio::test]
async fn autosave_association__test_should_not_save_and_return_false_if_a_callback_cancelled_saving(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = (
        CancelPirate::query().count().on(&tx).await.unwrap(),
        CancelShip::query().count().on(&tx).await.unwrap(),
    );
    let saved = Graph::create(CancelPirate::new().set(CancelPirate::catchphrase, "Arr"))
        .has_one(
            CancelPirate::ship,
            CancelShip::new().set(CancelShip::name, CANCEL),
        )
        .save()
        .on(&tx)
        .await;
    saved.unwrap_err();
    let after = (
        CancelPirate::query().count().on(&tx).await.unwrap(),
        CancelShip::query().count().on(&tx).await.unwrap(),
    );
    check("L1771", &(after.0 - before.0 + after.1 - before.1));
}

#[tokio::test]
async fn autosave_association__test_should_not_save_and_return_false_if_a_callback_cancelled_saving_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = (
        CancelPirate::query().count().on(&tx).await.unwrap(),
        CancelShip::query().count().on(&tx).await.unwrap(),
    );
    let saved = Graph::create(CancelShip::new().set(CancelShip::name, "The Vile Serpent"))
        .belongs_to(
            CancelShip::pirate,
            CancelPirate::new().set(CancelPirate::catchphrase, CANCEL),
        )
        .save()
        .on(&tx)
        .await;
    saved.unwrap_err();
    let after = (
        CancelPirate::query().count().on(&tx).await.unwrap(),
        CancelShip::query().count().on(&tx).await.unwrap(),
    );
    check("L1973", &(after.0 - before.0 + after.1 - before.1));
}

#[tokio::test]
async fn autosave_association__test_should_not_save_and_return_false_if_a_callback_cancelled_saving_in_either_create_or_update(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pirate = CancelPirate::new()
        .set(CancelPirate::catchphrase, CATCH)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let child = pirate
        .assoc(CancelPirate::birds)
        .create(CancelBird::new().set(CancelBird::name, "Posideons Killer"))
        .on(&tx)
        .await
        .unwrap();
    let saved = Graph::update(
        pirate
            .clone()
            .change()
            .set(CancelPirate::catchphrase, "Changed"),
    )
    .has_many(
        CancelPirate::birds,
        Graph::update(child.clone().change().set(CancelBird::name, CANCEL)),
    )
    .save()
    .on(&tx)
    .await;
    check("L2122", &saved.is_ok());
    check(
        "L2123",
        &CancelPirate::find(pirate.id)
            .on(&tx)
            .await
            .unwrap()
            .catchphrase,
    );
    check(
        "L2124",
        &CancelBird::find(child.id).on(&tx).await.unwrap().name,
    );

    let before = (
        CancelPirate::query().count().on(&tx).await.unwrap(),
        CancelBird::query().count().on(&tx).await.unwrap(),
    );
    let saved = Graph::create(CancelPirate::new().set(CancelPirate::catchphrase, "Arr"))
        .has_many(
            CancelPirate::birds,
            CancelBird::new().set(CancelBird::name, CANCEL),
        )
        .save()
        .on(&tx)
        .await;
    check("L2130/0:refute", &saved.is_ok());
    let after = (
        CancelPirate::query().count().on(&tx).await.unwrap(),
        CancelBird::query().count().on(&tx).await.unwrap(),
    );
    check("L2130", &(after.0 - before.0 + after.1 - before.1));
    // The two habtm classes.
    macro_rules! habtm {
        ($Pirate:ty, $Parrot:ty, $rel:expr) => {{
            let (pirate, parrots) = <$Pirate>::with_parrots(&tx).await;
            let graph = Graph::update(
                pirate
                    .clone()
                    .change()
                    .set(<$Pirate>::catchphrase, "Changed"),
            )
            .habtm_loaded(
                $rel,
                Graph::update(
                    parrots[0]
                        .clone()
                        .change()
                        .set(<$Parrot>::name, CANCEL_PARROT),
                ),
            );
            let saved = graph.save().on(&tx).await;
            check("L2122", &saved.is_ok());
            let (catchphrase, stored) = pirate.stored(&tx).await;
            check("L2123", &catchphrase);
            check("L2124", &stored[0].name);

            let before = (
                <$Pirate>::query().count().on(&tx).await.unwrap(),
                <$Parrot>::query().count().on(&tx).await.unwrap(),
            );
            let saved = Graph::create(<$Pirate>::new().set(<$Pirate>::catchphrase, "Arr"))
                .habtm($rel, <$Parrot>::new().set(<$Parrot>::name, CANCEL_PARROT))
                .save()
                .on(&tx)
                .await;
            check("L2130/0:refute", &saved.is_ok());
            let after = (
                <$Pirate>::query().count().on(&tx).await.unwrap(),
                <$Parrot>::query().count().on(&tx).await.unwrap(),
            );
            check("L2130", &(after.0 - before.0 + after.1 - before.1));
        }};
    }
    each_habtm_class!(habtm);
}

#[tokio::test]
async fn autosave_association__test_callbacks_on_child_when_parent_autosaves_child() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_iris();
    Graph::create(Eye::new())
        .has_one(Eye::iris, Iris::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    let counters = take_iris();
    for (line, n) in ["L318", "L319", "L320", "L321", "L322", "L323"]
        .into_iter()
        .zip(counters)
    {
        check(line, &n);
    }
}

#[tokio::test]
async fn autosave_association__test_callbacks_on_child_when_parent_autosaves_child_twice() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let eye = Graph::create(Eye::new())
        .has_one(Eye::iris, Iris::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    take_iris();
    // `eye.update!(iris: Iris.new)`: the new iris is the one `eye.iris` returns.
    Graph::of(&eye)
        .has_one(Eye::iris, Iris::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    let counters = take_iris();
    for (line, n) in ["L329", "L330", "L331", "L332", "L333", "L334"]
        .into_iter()
        .zip(counters)
    {
        check(line, &n);
    }
}

#[tokio::test]
async fn autosave_association__test_callbacks_on_child_when_child_autosaves_parent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_iris();
    Graph::create(Iris::new())
        .belongs_to(Iris::eye, Eye::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    let counters = take_iris();
    for (line, n) in ["L349", "L350", "L351", "L352", "L353", "L354"]
        .into_iter()
        .zip(counters)
    {
        check(line, &n);
    }
}

#[tokio::test]
async fn autosave_association__test_callbacks_on_child_when_child_autosaves_parent_twice() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_iris();
    let iris = Graph::create(Iris::new())
        .belongs_to(Iris::eye, Eye::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    // The counters live on the instance in Rails: both saves add to the same six.
    let created = take_iris();
    Graph::update(iris.clone().change())
        .belongs_to(Iris::eye, Eye::new())
        .save()
        .on(&tx)
        .await
        .unwrap();
    let updated = take_iris();
    let counters: Vec<u32> = created.iter().zip(updated).map(|(a, b)| a + b).collect();
    for (line, n) in ["L360", "L361", "L362", "L363", "L364", "L365"]
        .into_iter()
        .zip(counters)
    {
        check(line, &n);
    }
}

#[tokio::test]
async fn autosave_association__test_after_save_callback_with_autosave() {
    use loco_orm_conformance::ar::assoc::a3::{CountedComment, CountedPost, POST_COMMENTS_COUNT};
    use std::sync::atomic::Ordering;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    CountedComment::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    POST_COMMENTS_COUNT.store(-1, Ordering::SeqCst);
    let post = Graph::create(
        CountedPost::new()
            .set(CountedPost::title, "Test")
            .set(CountedPost::body, "..."),
    )
    .has_many(
        CountedPost::comments,
        CountedComment::new().set(CountedComment::body, "..."),
    )
    .save()
    .on(&tx)
    .await
    .unwrap();
    check(
        "L2413",
        &post
            .related(CountedPost::comments)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    check("L2414", &POST_COMMENTS_COUNT.load(Ordering::SeqCst));
}

// ---- nothing attached, nothing sent (unit A3) ---------------------------------------------------

/// `assert_no_queries { firm.save! }` after the association was reset: a graph with nothing
/// attached and nothing changed sends no statement, and nothing is loaded to find out.
async fn saving_an_untouched_firm_sends_nothing(key: &str) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let (saved, sql) = capture(Graph::of(&firm).save().on(&tx)).await;
    saved.unwrap();
    check(key, &sql.statements.len());
}

#[tokio::test]
async fn autosave_association__test_should_not_load_the_associated_model() {
    saving_an_untouched_firm_sends_nothing("L294").await;
}

#[tokio::test]
async fn autosave_association__test_should_not_load_the_associated_model_3() {
    saving_an_untouched_firm_sends_nothing("L1099").await;
}
