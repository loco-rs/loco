//! `associations/inverse_associations_test.rb` (unit I1, D110).
//!
//! Rails finds an inverse by name; here it is declared on both sides, as `inverse_of =
//! relation` (`src/ar/assoc/i1.rs`), and `has_inverse(rel)` / `inverse_of(rel)` are the
//! introspection. A reflection is compared as the oracle records it (`reflection`).
//!
//! A row that shares one Ruby object with its parent (`human.equal?(face.human)`, then a change
//! through one name read through the other) has no counterpart: a loaded row owns its data. Such
//! a row ports the assertion before the first change, and the later ones are comments (they
//! assert aliasing; `tests/ui/associations__inverse_associations__*` shows that the change does not
//! compile).
use loco_orm::{has_inverse, inverse_of};
use loco_orm_conformance::ar::assoc::i1::{
    interest, reflection, AdminAccount, Bulb, Car, Club, Comment, Face, FacePolymorphicHumanRecord,
    Human, Interest, LoadedInterest, MixedCaseMonkey, Post, Room, Sponsor, User,
};
use loco_orm_conformance::ar::assoc::t1::Sponsor as T1Sponsor;
use loco_orm_conformance::ar::cr::{CrCar, CrCarReview};
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;

use super::not_shared;

/// A reflection of a `Cpk::` model: the conformance models are `Cr*`, Rails' are `Cpk::*`.
#[allow(
    clippy::large_types_passed_by_value,
    reason = "call sites of the port pass the value by value; test code"
)]
fn cpk_reflection(info: Option<RelationInfo>) -> serde_json::Value {
    let mut value = reflection(info);
    if let Some(name) = value["active_record"].as_str().map(|n| format!("Cpk::{n}")) {
        value["active_record"] = serde_json::Value::String(name);
    }
    value
}

/// `fixtures :humans, :faces, :interests` (the shape of the tests that read them).
const FIXTURES: &[&str] = &["humans", "faces", "interests"];

// ---- AutomaticInverseFindingTests ---------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_has_one_and_belongs_to_should_find_inverse_automatically_on_multiple_word_name(
) {
    let _cx = Cx::new(&[]).await;
    // `monkey_reflection` is `MixedCaseMonkey.human`, `human_reflection` is `Human.mixed_case_monkey`.
    check("L39", &has_inverse(MixedCaseMonkey::human));
    check("L40", &reflection(inverse_of(MixedCaseMonkey::human)));
    check("L42", &has_inverse(Human::mixed_case_monkey));
    check("L43", &reflection(inverse_of(Human::mixed_case_monkey)));
}

#[tokio::test]
async fn associations__inverse_associations__test_has_many_and_belongs_to_should_find_inverse_automatically_for_model_in_module(
) {
    // `Admin::Account` / `Admin::User` are the structs `AdminAccount` / `AdminUser`; `reflection`
    // spells the module as Rails does.
    let _cx = Cx::new(&[]).await;
    check("L50", &has_inverse(AdminAccount::users));
    check("L51", &reflection(inverse_of(AdminAccount::users)));
}

#[tokio::test]
async fn associations__inverse_associations__test_has_one_and_belongs_to_should_find_inverse_automatically(
) {
    let _cx = Cx::new(&[]).await;
    check("L58", &has_inverse(Car::bulb));
    check("L59", &reflection(inverse_of(Car::bulb)));
    check("L61", &has_inverse(Bulb::car));
    check("L62", &reflection(inverse_of(Bulb::car)));
}

#[tokio::test]
async fn associations__inverse_associations__test_has_many_and_belongs_to_should_find_inverse_automatically(
) {
    let _cx = Cx::new(&[]).await;
    check("L69", &has_inverse(Comment::ratings));
    check("L70", &reflection(inverse_of(Comment::ratings)));
}

#[tokio::test]
async fn associations__inverse_associations__test_has_many_and_belongs_to_should_find_inverse_automatically_for_extension_block(
) {
    let _cx = Cx::new(&[]).await;
    // The extension block is Rails' own addition to the collection; the relation is `Post#comments`.
    check("L77", &has_inverse(Post::comments));
    check("L78", &reflection(inverse_of(Post::comments)));
}

#[tokio::test]
async fn associations__inverse_associations__test_has_one_and_belongs_to_with_non_default_foreign_key_should_not_find_inverse_automatically(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let user = User::new().create().on(&tx).await.unwrap();
    let owned_room = Room::new()
        .set(Room::owner_id, user.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `user.room` reads `rooms.user_id`, which is NULL: no room, and `owned_room.user` none.
    check(
        "L99",
        &user
            .related(User::room)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(|r| r.id),
    );
    check(
        "L100",
        &owned_room
            .related(Room::user)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(|u| u.id),
    );
    let owner = owned_room
        .related(Room::owner)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L102", &owner);
    let room = user
        .related(User::owned_room)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L103", &room);
}

#[tokio::test]
async fn associations__inverse_associations__test_has_one_and_belongs_to_with_custom_association_name_should_not_find_wrong_inverse_automatically(
) {
    let _cx = Cx::new(&[]).await;
    // `Room.user` has the inverse `User.room`; `Room.owner` and `User.owned_room` declare none.
    check("L111", &has_inverse(Room::user));
    check("L112", &reflection(inverse_of(Room::user)));
    check("L114", &!has_inverse(Room::owner));
    check("L115", &reflection(inverse_of(Room::owner)));
}

#[tokio::test]
async fn associations__inverse_associations__test_polymorphic_and_has_many_through_relationships_should_not_have_inverses(
) {
    let _cx = Cx::new(&[]).await;
    // `Sponsor#sponsorable` is a polymorphic belongs_to, `Club#members` a has_many :through.
    check("L218/0:assert", &!has_inverse(T1Sponsor::sponsorable));
    check("L222/0:assert", &!has_inverse(Club::members));
}

#[tokio::test]
async fn associations__inverse_associations__test_polymorphic_has_one_should_find_inverse_automatically(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L228",
        &has_inverse(Human::polymorphic_face_without_inverse),
    );
}

#[tokio::test]
async fn associations__inverse_associations__test_has_many_inverse_of_derived_automatically_despite_of_composite_foreign_key(
) {
    let _cx = Cx::new(&[]).await;
    check("L234", &has_inverse(CrCar::car_reviews));
    check("L235", &cpk_reflection(inverse_of(CrCar::car_reviews)));
}

#[tokio::test]
async fn associations__inverse_associations__test_belongs_to_inverse_of_derived_automatically_despite_of_composite_foreign_key(
) {
    let _cx = Cx::new(&[]).await;
    check("L241", &has_inverse(CrCarReview::car));
    check("L242", &cpk_reflection(inverse_of(CrCarReview::car)));
}

// ---- InverseAssociationTest ---------------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_should_allow_for_inverse_of_options_in_associations(
) {
    let _cx = Cx::new(&[]).await;
    // `Class.new(ActiveRecord::Base).has_many(:wheels, inverse_of: :car)`: an anonymous class. A model is a struct with a
    // name, and its `inverse_of` is checked when it compiles, so the other side is declared too.
    let shown = |info| {
        let mut shown = reflection(Some(info));
        shown["active_record"] = serde_json::Value::Null;
        shown
    };
    let wheels = shown(RelationInfo::describe(OptionCar::wheels));
    check("L248", &serde_json::json!({ ":wheels": wheels }));
    let engine = shown(RelationInfo::describe(OptionCar::engine));
    check("L252", &serde_json::json!({ ":engine": engine }));
    let car = shown(RelationInfo::describe(OptionDriver::car));
    check("L256", &serde_json::json!({ ":car": car }));
}

/// The declarations of the three anonymous classes (`:248`, `:252`, `:256`), and the sides they name.
#[model(table_name = "cars")]
#[has_many(wheels: OptionWheel, foreign_key = car_id, inverse_of = car)]
#[has_one(engine: OptionWheel, foreign_key = engine_car_id, inverse_of = engine_car)]
#[has_one(driver: OptionDriver, foreign_key = car_id, inverse_of = car)]
pub struct OptionCar {
    pub id: Id<OptionCar>,
}

#[model(table_name = "wheels")]
#[belongs_to(car: OptionCar, foreign_key = car_id, inverse_of = wheels)]
#[belongs_to(engine_car: OptionCar, foreign_key = engine_car_id, inverse_of = engine)]
pub struct OptionWheel {
    pub id: Id<OptionWheel>,
    pub car_id: Option<Id<OptionCar>>,
    pub engine_car_id: Option<Id<OptionCar>>,
}

#[model(table_name = "drivers")]
#[belongs_to(car: OptionCar, foreign_key = car_id, inverse_of = driver)]
pub struct OptionDriver {
    pub id: Id<OptionDriver>,
    pub car_id: Option<Id<OptionCar>>,
}

#[tokio::test]
async fn associations__inverse_associations__test_should_be_able_to_ask_a_reflection_if_it_has_an_inverse(
) {
    let _cx = Cx::new(&[]).await;
    check("L263", &has_inverse(Human::face));
    check("L266", &has_inverse(Human::interests));
    check("L269", &has_inverse(Face::human));
    check("L272", &!has_inverse(Club::sponsor));
    check("L275", &!has_inverse(Club::memberships));
    check("L278", &!has_inverse(Sponsor::sponsor_club));
}

#[tokio::test]
async fn associations__inverse_associations__test_inverse_of_method_should_supply_the_actual_reflection_instance_it_is_the_inverse_of(
) {
    let _cx = Cx::new(&[]).await;
    check("L283", &reflection(inverse_of(Human::face)));
    check("L286", &reflection(inverse_of(Human::interests)));
    check("L289", &reflection(inverse_of(Face::human)));
}

#[tokio::test]
async fn associations__inverse_associations__test_associations_with_no_inverse_of_should_return_nil(
) {
    let _cx = Cx::new(&[]).await;
    check("L294", &reflection(inverse_of(Club::sponsor)));
    check("L297", &reflection(inverse_of(Club::memberships)));
    check("L300", &reflection(inverse_of(Sponsor::sponsor_club)));
}

#[tokio::test]
async fn associations__inverse_associations__test_this_inverse_stuff() {
    use loco_orm_conformance::ar::assoc::sx::{SxFirm, SxLeadDeveloper, SxProject};
    let cx = Cx::new(&["companies", "developers", "projects"]).await;
    let tx = cx.tx().await;
    let firm = SxFirm::new()
        .set(SxFirm::name, "Adequate Holdings")
        .create()
        .on(&tx)
        .await
        .unwrap();
    SxProject::new()
        .set(SxProject::name, "Project 1")
        .set(SxProject::firm_id, firm.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    SxLeadDeveloper::new()
        .set(SxLeadDeveloper::name, "Gorbypuff")
        .set(SxLeadDeveloper::firm_id, firm.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let new_project = SxProject::query()
        .order(SxProject::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L319", &inverse_of(SxProject::lead_developer).is_some());
    let lead = new_project
        .related(SxProject::lead_developer)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L320", &lead.is_some());
}

// ---- InverseHasOneTests -------------------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_child_on_find(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let humans = Human::query()
        .filter(Human::name.eq("Gordon"))
        .includes(Human::face)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let human = &humans[0];
    let binding = human.face();
    let face = binding.as_ref().unwrap();
    // The face carries the human it was loaded through: no statement for `face.human`. The
    // changes to `human.name` and `face.human.name` that follow assert that they are one object.
    check("L330", &face.human().unwrap().name);
    not_shared(&["L332", "L334"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_eager_loaded_child_on_find(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let humans = Human::query()
        .filter(Human::name.eq("Gordon"))
        .includes(Human::face)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // The changes of `human.name` and `face.human.name` that follow each load (L342, L344, L350,
    // L352) assert that they are one object.
    check(
        "L340",
        &humans[0].face().as_ref().unwrap().human().unwrap().name,
    );
    // `includes: :face, order: "faces.id"`: ordering by the other table loads the face by a JOIN.
    let humans = Human::query()
        .filter(Human::name.eq("Gordon"))
        .eager_load(Human::face)
        .order(Face::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L348",
        &humans[0].face().as_ref().unwrap().human().unwrap().name,
    );
    not_shared(&["L342", "L344", "L350", "L352"]);
}

/// Every interest of `$human`, not only the first, holds its human.
macro_rules! each_child_has_its_parent {
    ($human:expr) => {{
        let human = &$human;
        assert!(human.interests().len() > 1);
        for interest in human.interests() {
            assert_eq!(interest.human().unwrap().name, human.name);
        }
    }};
}

// ---- InverseHasManyTests ------------------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_every_child_on_find(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let humans = Human::query()
        .filter(Human::name.eq("Gordon"))
        .includes(Human::interests)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `#0` is the first interest; the rest of the loop reads a name changed through another
    // interest (one shared object), which a loaded row does not do.
    check("L433", &humans[0].interests()[0].human().unwrap().name);
    each_child_has_its_parent!(humans[0]);
    not_shared(&[
        "L435#0", "L437#0", "L433#1", "L435#1", "L437#1", "L433#2", "L435#2", "L437#2",
    ]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_eager_loaded_children(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let humans = Human::query()
        .filter(Human::name.eq("Gordon"))
        .includes(Human::interests)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // As above, the rest of each loop (after a change of `human.name` or `interest.human.name`)
    // asserts that the interests share one object.
    check("L466", &humans[0].interests()[0].human().unwrap().name);
    each_child_has_its_parent!(humans[0]);
    // `includes: :interests, order: "interests.id"`: ordering by the other table loads the
    // interests by a JOIN.
    let humans = Human::query()
        .filter(Human::name.eq("Gordon"))
        .eager_load(Human::interests)
        .order(Interest::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L476", &humans[0].interests()[0].human().unwrap().name);
    each_child_has_its_parent!(humans[0]);
    not_shared(&[
        "L468#0", "L470#0", "L466#1", "L468#1", "L470#1", "L466#2", "L468#2", "L470#2", "L478#0",
        "L480#0", "L476#1", "L478#1", "L480#1", "L476#2", "L478#2", "L480#2",
    ]);
}

#[tokio::test]
async fn associations__inverse_associations__test_raise_record_not_found_error_when_invalid_ids_are_passed(
) {
    // `Interest.delete_all`: no interest fixtures are loaded, so every id below is invalid.
    let cx = Cx::new(&["humans"]).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    check_err(
        "L646",
        &human
            .related(Human::interests)
            .find(245_324_523)
            .on(&tx)
            .await,
    );
    check_err(
        "L649",
        &human
            .related(Human::interests)
            .find_many([8_432_342, 2_390_102_913, 2_453_245_234_523_452])
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn associations__inverse_associations__test_raise_record_not_found_error_when_no_ids_are_passed(
) {
    let cx = Cx::new(&["humans"]).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    // `find()` with no id cannot be written: `find` takes the key, and `find_many` of no keys answers no rows.
    // The nearest call, a key that no row has, raises the same class.
    let found = human.related(Human::interests).find(0).on(&tx).await;
    check_err("L655", &found);
    let model = match found {
        Err(loco_orm::Error::NotFound { model, .. }) => model,
        other => panic!("{other:?}"),
    };
    let none = human
        .related(Human::interests)
        .find_many([0; 0])
        .on(&tx)
        .await;
    if !none.unwrap().is_empty() {
        panic!("no keys, no rows");
    }
    check("L657", &model);
    loco_orm_conformance::oracle::unchecked(
        "L658",
        &["assert_equal"],
        "the error names the key column in its text alone",
    );
}

// ---- InverseBelongsToTests ----------------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_child_instance_should_be_shared_with_parent_on_find(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let faces = Face::query()
        .filter(Face::description.eq("trusting"))
        .includes(Face::human)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `human.face` is the face the human was loaded through: no statement for it. The changes to
    // `face.description` and `human.face.description` that follow assert that they are one object.
    check(
        "L725",
        &faces[0]
            .human()
            .unwrap()
            .face()
            .as_ref()
            .unwrap()
            .description,
    );
    not_shared(&["L727", "L729"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_eager_loaded_child_instance_should_be_shared_with_parent_on_find(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let faces = Face::query()
        .filter(Face::description.eq("trusting"))
        .includes(Face::human)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // The changes of `face.description` and `human.face.description` that follow each load assert
    // that they are one object.
    check(
        "L735",
        &faces[0]
            .human()
            .unwrap()
            .face()
            .as_ref()
            .unwrap()
            .description,
    );
    // `includes: :human, order: "humans.id"`: ordering by the other table loads the human by a
    // JOIN.
    let faces = Face::query()
        .filter(Face::description.eq("trusting"))
        .eager_load(Face::human)
        .order(Human::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L743",
        &faces[0]
            .human()
            .unwrap()
            .face()
            .as_ref()
            .unwrap()
            .description,
    );
    not_shared(&["L737", "L739", "L745", "L747"]);
}

// ---- rows whose subject has no counterpart yet (GAPS-PP) ----

#[tokio::test]
async fn associations__inverse_associations__test_child_instance_should_be_shared_with_parent_on_find_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let faces = Face::query()
        .filter(Face::description.eq("confused"))
        .includes(Face::polymorphic_human)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // The parent is reached through the face's polymorphic reference; the face is then read
    // back through `human.polymorphic_face` (a statement here, none in Rails, which shares the
    // object: the aliasing is `na(R17)`). The later changes assert that they are one object.
    let Some(FacePolymorphicHumanRecord::Human(owner)) = faces[0].polymorphic_human() else {
        panic!("the confused face has a human");
    };
    let human = Human::query()
        .filter(Human::id.eq(owner.id))
        .includes(Human::polymorphic_face)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L932",
        &human.polymorphic_face().as_ref().unwrap().description,
    );
    not_shared(&["L934", "L936"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_eager_loaded_child_instance_should_be_shared_with_parent_on_find_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let faces = Face::query()
        .filter(Face::description.eq("confused"))
        .includes(Face::polymorphic_human)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // The parent is reached through the face's polymorphic reference; the face is then read
    // back through `human.polymorphic_face` (a statement here, none in Rails, which shares the
    // object: the aliasing is `na(R17)`). The later changes assert that they are one object.
    let Some(FacePolymorphicHumanRecord::Human(owner)) = faces[0].polymorphic_human() else {
        panic!("the confused face has a human");
    };
    let human = Human::query()
        .filter(Human::id.eq(owner.id))
        .includes(Human::polymorphic_face)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L942",
        &human.polymorphic_face().as_ref().unwrap().description,
    );
    // `includes: :human, order: "humans.id"`: the second load joins `human`, which the confused
    // face does not have, and reads the polymorphic human again.
    let faces = Face::query()
        .filter(Face::description.eq("confused"))
        .eager_load(Face::human)
        .includes(Face::polymorphic_human)
        .order(Human::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let Some(FacePolymorphicHumanRecord::Human(owner)) = faces[0].polymorphic_human() else {
        panic!("the confused face has a human");
    };
    let face = owner
        .related(Human::polymorphic_face)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L950", &face.description);
    not_shared(&["L944", "L946", "L952", "L954"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_trying_to_access_inverses_that_dont_exist_shouldnt_raise_an_error(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Face#puzzled_polymorphic_human` names an inverse nothing declares: reading it is fine.
    // `assert_nothing_raised { Face.first.puzzled_polymorphic_human }`: the read succeeds, and
    // `Face.first` has none.
    let face = Face::query()
        .includes(Face::puzzled_polymorphic_human)
        .first()
        .on(&tx)
        .await;
    let read = face.map(|f| f.unwrap().puzzled_polymorphic_human().is_none());
    check_held(
        "L1041",
        &["assert_nothing_raised"],
        matches!(read, Ok(true)),
    );
}

#[tokio::test]
async fn associations__inverse_associations__test_that_we_can_create_associations_that_have_the_same_reciprocal_name_from_different_models(
) {
    use loco_orm_conformance::ar::assoc::hs::{HsHuman, HsInterest, HsZine};
    let cx = Cx::new(&["humans", "interests", "zines"]).await;
    let tx = cx.tx().await;
    // `interest.build_zine(..); interest.build_human(..); interest.save!`: the human is saved
    // first (declaration order), then the zine, then one `UPDATE` of both foreign keys.
    let interest = HsInterest::query()
        .order(HsInterest::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let saved = Graph::of(&interest)
        .belongs_to(
            HsInterest::zine,
            Graph::create(HsZine::new().set(HsZine::title, "Get Some in Winter! 2008")),
        )
        .belongs_to(
            HsInterest::human,
            Graph::create(HsHuman::new().set(HsHuman::name, "Gordon")),
        )
        .save()
        .on(&tx)
        .await;
    check("L1071", &saved.is_ok());
}

/// `human.interests.find(interest.id)` is one scoped statement and leaves the association
/// unloaded (`inverse_associations_test.rb:603`). The owner-scoped `related(..).find` is a
/// query, so nothing is cached on the proxy.
#[tokio::test]
async fn associations__inverse_associations__test_find_on_child_instance_with_id_should_not_load_all_child_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    let interest = Interest::new()
        .set(Interest::human_id, Some(human.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let interests = human.assoc(Human::interests);
    let target = interests.collection();
    interests.query().find(interest.id).on(&tx).await.unwrap();
    check("L608", &!target.loaded());
}

/// `interest = interests(:trainspotting)` and `created_human = Human.create!(name: "wrong human")`.
async fn interest_and_wrong_human(tx: &Transaction<'_>) -> (Interest, Human) {
    let interest = Interest::find(loco_orm_conformance::fixtures::interests::TRAINSPOTTING)
        .on(tx)
        .await
        .unwrap();
    let wrong = Human::new()
        .set(Human::name, "wrong human")
        .create()
        .on(tx)
        .await
        .unwrap();
    (interest, wrong)
}

/// An interest read through a human, holding that human as its `human`.
type HeldInterest = LoadedInterest<(loco_orm::load::Seeded<interest::human>, ())>;

/// `found.detect { |i| i.id == interest.id }.human`, read from the interest the query returned: a
/// child of another human must not answer with the human the query started from.
fn human_of(found: &[HeldInterest], interest: &Interest) -> serde_json::Value {
    let found = found.iter().find(|i| i.id == interest.id).unwrap();
    let mut shown = loco_orm_conformance::ser::Ser::ser(found.human().unwrap());
    shown["attributes"]["add_callback_called"] = serde_json::json!(false);
    shown
}

#[tokio::test]
async fn associations__inverse_associations__test_or_does_not_set_inverse_when_incorrect() {
    // Rails has the bodies of this row and the next one under each other's name.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (interest, wrong) = interest_and_wrong_human(&tx).await;
    let found = wrong
        .related(Human::interests)
        .unscope(Clause::Where)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L887", &human_of(&found, &interest));
}

#[tokio::test]
async fn associations__inverse_associations__test_unscope_does_not_set_inverse_when_incorrect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (interest, wrong) = interest_and_wrong_human(&tx).await;
    let human = interest
        .related(Interest::human)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let found = wrong
        .related(Human::interests)
        .or(human.related(Human::interests))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L878", &human_of(&found, &interest));
}

/// `with_automatic_scope_inversing(contacts, company)`: an inverse is declared here, so the
/// block is the declaration (D246, D1200).
#[tokio::test]
async fn associations__inverse_associations__test_has_many_and_belongs_to_with_a_scope_and_automatic_scope_inversing_should_find_inverse_automatically(
) {
    use loco_orm_conformance::ar::assoc::ri::{Company, SpecialContract};
    let _cx = Cx::new(&[]).await;
    // L122 `assert contacts_reflection.scope`; L123 `assert_not company_reflection.scope`.
    if !RelationInfo::describe(Company::special_contracts).scoped {
        panic!("scope not recorded on the declaration");
    }
    check(
        "L123",
        &RelationInfo::describe(SpecialContract::company)
            .scoped
            .then_some(1),
    );
    check("L126", &has_inverse(Company::special_contracts));
    check("L127", &reflection(inverse_of(Company::special_contracts)));
    // `company_reflection.inverse_of` is none, so it is not the `special_contracts` reflection.
    check("L128", &reflection(inverse_of(SpecialContract::company)));
    // The model names the inverse. That Rails finds it by itself is the known gap.
    let _ = known_gap(Dialect::current(), "automatic-scope-inversing");
}

#[tokio::test]
async fn associations__inverse_associations__test_has_one_and_belongs_to_with_a_scope_and_automatic_scope_inversing_should_find_inverse_automatically(
) {
    use loco_orm_conformance::ar::assoc::ri::{Author, Post};
    let _cx = Cx::new(&[]).await;
    // L136 `assert post_reflection.scope`; L137 `assert_not author_reflection.scope`.
    if !RelationInfo::describe(Author::recent_post).scoped {
        panic!("scope not recorded on the declaration");
    }
    check(
        "L137",
        &RelationInfo::describe(Post::author).scoped.then_some(1),
    );
    check("L140", &has_inverse(Author::recent_post));
    check("L141", &reflection(inverse_of(Author::recent_post)));
    // The inverse of `Post#author` is `Author#post`, not the scoped `recent_post`.
    check("L142", &reflection(inverse_of(Post::author)));
    // The model names the inverse. That Rails finds it by itself is the known gap.
    let _ = known_gap(Dialect::current(), "automatic-scope-inversing");
}

/// A subscription built through `book.subscriptions` reads its book through the scoped
/// `belongs_to`, which a book made invisible does not satisfy.
#[tokio::test]
async fn associations__inverse_associations__test_has_many_with_scoped_belongs_to_does_not_find_inverse_automatically(
) {
    use loco_orm_conformance::ar::assoc::ri::{Book, Subscription};
    let cx = Cx::new(&["books"]).await;
    let tx = cx.tx().await;
    let tlg = loco_orm_conformance::fixtures::books::TLG;
    // `book.update_attribute(:author_visibility, :invisible)`
    Book::filter(Book::id.eq(Id::new(tlg)))
        .change()
        .set(Book::author_visibility, Some(1))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let book = Book::find(tlg).on(&tx).await.unwrap();
    // `book.subscriptions.new.book`: the new row has the key of the book, which the scope of its `book` leaves out.
    let read = async || {
        let built = book.assoc(Book::subscriptions).build(Subscription::new());
        let new = Subscription::new().set(Subscription::book_id, built.get(Subscription::book_id));
        new.related(Subscription::book).first().on(&tx).await
    };
    check("L150", &read().await.unwrap().map(|b| b.id));
    // `assert_not subscription_reflection.scope`, `assert book_reflection.scope`: Rails recorded the scope, a proc.
    check(
        "L155",
        &RelationInfo::describe(Book::subscriptions)
            .scoped
            .then_some(1),
    );
    check_held(
        "L156",
        &["assert"],
        RelationInfo::describe(Subscription::book).scoped,
    );
    // Inside `with_automatic_scope_inversing`; an inverse is declared here, and this relation declares none.
    check("L159", &read().await.unwrap().map(|b| b.id));
}

// ---- unit XI (D2808): not shared, and the collection a `has_many_inversing` keeps once ------------------------

/// The refutations after a change of one of two loaded rows (`refute_equal interest.topic, iz.topic`).
#[track_caller]
fn never_shared(keys: [&str; 2]) {
    for key in keys {
        loco_orm_conformance::oracle::unchecked(
            key,
            &["refute_equal"],
            "two loaded rows are two values, whatever the ORM does",
        );
    }
}

/// `interest.human.interests` holds the interest; the inverse is a `has_many`, so it is not the same object (`:772`).
#[tokio::test]
async fn associations__inverse_associations__test_should_not_try_to_set_inverse_instances_when_the_inverse_is_a_has_many(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let interest = Interest::find(loco_orm_conformance::fixtures::interests::TRAINSPOTTING);
    let interest = interest.on(&tx).await.unwrap();
    let human = interest.related(Interest::human).first().on(&tx).await;
    let human = human.unwrap().unwrap();
    let interests = human.related(Human::interests).all().on(&tx).await.unwrap();
    check_held("L775", &["refute_nil"], !interests.is_empty());
    let iz = interests.iter().find(|i| i.id == interest.id);
    check_held("L777", &["refute_nil"], iz.is_some());
    check("L778", &iz.unwrap().topic);
    never_shared(["L780", "L782"]);
}

/// `with_has_many_inversing` (`Human.new`, `Interest.new(human: human)`, `human.interests << interest`): the draft owner's
/// collection holds the interest once (`:819`). A human without a key cannot be named by the interest too, so the half of the
/// test that could make a second entry is the known gap; the two rows after this one have it, with a stored human.
#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_does_not_add_duplicate_associated_objects(
) {
    let cx = Cx::new(FIXTURES).await;
    let graph = Graph::create(Human::new()).has_many(Human::interests, Interest::new());
    let _ = &cx;
    check("L824", &graph.attached(Human::interests));
    let _ = known_gap(Dialect::current(), "built-record-inverse");
}

/// A collection that is loaded, then `human.interests << Interest.new(human: human)`: the saved row is in it once (`:828`).
#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_does_not_add_unsaved_duplicate_records_when_collection_is_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    let mut interests = human.assoc(Human::interests).collection();
    interests.load().on(&tx).await.unwrap();
    // The new interest names its human itself, and is added to that human's collection.
    interests.build(Interest::new().set(Interest::human_id, Some(human.id)));
    interests.save_built().on(&tx).await.unwrap();
    if !interests.loaded() || !interests.built().is_empty() {
        panic!("the collection is loaded and holds nothing built");
    }
    check("L834", &interests.size().on(&tx).await.unwrap());
    let stored = human.related(Human::interests).count().on(&tx).await;
    if stored.unwrap() != 1 {
        panic!("one interest is stored");
    }
}

/// A collection that is loaded, `Interest.create!(human: human)`, then `human.interests << interest`: the saved row is in it once (`:838`).
#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_does_not_add_saved_duplicate_records_when_collection_is_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create().on(&tx).await.unwrap();
    let association = human.assoc(Human::interests);
    let mut interests = association.collection();
    interests.load().on(&tx).await.unwrap();
    let interest = Interest::new()
        .set(Interest::human_id, Some(human.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    interests.append(association.push(&interest).on(&tx).await.unwrap());
    if !interests.loaded() {
        panic!("the collection is loaded");
    }
    check("L844", &interests.size().on(&tx).await.unwrap());
    let stored = human.related(Human::interests).count().on(&tx).await;
    if stored.unwrap() != 1 {
        panic!("one interest is stored");
    }
}

/// `book.subscribers.new(nick: ..)`, saved: the reloaded collection holds the subscriber, once (`:203`, unit XI, D2808). Rails finds the plural
/// inverse of `Subscription#book` by itself (`automatically_invert_plural_associations`); here it is declared, which `has_inverse` reads.
#[tokio::test]
async fn associations__inverse_associations__test_belongs_to_should_find_inverse_has_many_automatically(
) {
    use loco_orm_conformance::ar::assoc::xi::{XBook, XSubscriber, XSubscription};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    check_held("L204", &["assert_equal"], has_inverse(XSubscription::book));
    let book = XBook::new().create().on(&tx).await.unwrap();
    Graph::of(&book)
        .through(
            XBook::subscribers,
            XSubscriber::new().set(XSubscriber::nick, "Nickname"),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let subscribers = book
        .related(XBook::subscribers)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L211",
        &loco_orm_conformance::ar::assoc::q3::Relation("Subscriber", subscribers),
    );
    check(
        "L212",
        &book
            .related(XBook::subscribers)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

/// The rows that count calls of `add_called` run one at a time: the counter is the process's.
static CALLBACK_COUNT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// `with_has_many_inversing`: reading `interest.human_with_callbacks` sets the inverse collection without running
/// the parent's `after_add` (`:812`, unit XI, D2808). Reading a row never adds to a collection here.
#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_does_not_trigger_association_callbacks_on_set_when_the_inverse_is_a_has_many(
) {
    use loco_orm_conformance::ar::assoc::xi::{CbHuman, CbInterest, ADD_CALLED};
    use std::sync::atomic::Ordering;
    let _alone = CALLBACK_COUNT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = ADD_CALLED.load(Ordering::SeqCst);
    let interest = CbInterest::query()
        .includes(CbInterest::human_with_callbacks)
        .find(Id::new(
            loco_orm_conformance::fixtures::interests::TRAINSPOTTING,
        ))
        .on(&tx)
        .await
        .unwrap();
    let human = interest.human_with_callbacks();
    check_held(
        "L815",
        &["refute_predicate"],
        human.is_some() && ADD_CALLED.load(Ordering::SeqCst) == before,
    );
    // The callback does run when an interest is added.
    human
        .unwrap()
        .assoc(CbHuman::interests_with_callbacks)
        .create(CbInterest::new())
        .on(&tx)
        .await
        .unwrap();
    if ADD_CALLED.load(Ordering::SeqCst) != before + 1 {
        panic!("the callback runs when the collection itself is written");
    }
}

/// The polymorphic twin of `should_not_try_to_set_inverse_instances_when_the_inverse_is_a_has_many`: `llama_wrangling` belongs to
/// Gordon through `polymorphic_human` (`:1004`).
#[tokio::test]
async fn associations__inverse_associations__test_should_not_try_to_set_inverse_instances_when_the_inverse_is_a_has_many_2(
) {
    use loco_orm_conformance::ar::assoc::xi::{PHuman, PInterest, PInterestHumanRecord};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let interest = PInterest::query()
        .includes(PInterest::polymorphic_human)
        .find(loco_orm_conformance::fixtures::interests::LLAMA_WRANGLING)
        .on(&tx)
        .await
        .unwrap();
    let Some(PInterestHumanRecord::PHuman(human)) = interest.polymorphic_human() else {
        panic!("the interest has a human");
    };
    let interests = human.related(PHuman::polymorphic_interests).all();
    let interests = interests.on(&tx).await.unwrap();
    check_held("L1007", &["refute_nil"], !interests.is_empty());
    let iz = interests.iter().find(|i| i.id == interest.id);
    check_held("L1009", &["refute_nil"], iz.is_some());
    check("L1010", &iz.unwrap().topic);
    never_shared(["L1012", "L1014"]);
}

/// `polymorphic_human_with_callbacks` read from an interest sets the inverse without running `after_add` (`:1032`).
#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_does_not_trigger_association_callbacks_on_set_when_the_inverse_is_a_has_many_2(
) {
    use loco_orm_conformance::ar::assoc::xi::{
        CbPHuman, CbPInterest, CbPInterestHumanRecord, ADD_CALLED,
    };
    use std::sync::atomic::Ordering;
    let _alone = CALLBACK_COUNT.lock().await;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = ADD_CALLED.load(Ordering::SeqCst);
    let interest = CbPInterest::query()
        .includes(CbPInterest::polymorphic_human)
        .find(Id::new(
            loco_orm_conformance::fixtures::interests::LLAMA_WRANGLING,
        ))
        .on(&tx)
        .await
        .unwrap();
    let human = interest.polymorphic_human();
    check_held(
        "L1035",
        &["refute_predicate"],
        human.is_some() && ADD_CALLED.load(Ordering::SeqCst) == before,
    );
    // The callback does run when an interest is added.
    let Some(CbPInterestHumanRecord::CbPHuman(human)) = human else {
        panic!("the interest has a human");
    };
    human
        .assoc(CbPHuman::polymorphic_interests_with_callbacks)
        .create(CbPInterest::new())
        .on(&tx)
        .await
        .unwrap();
    if ADD_CALLED.load(Ordering::SeqCst) != before + 1 {
        panic!("the callback runs when the collection itself is written");
    }
}

// ---- unit XI (D2809): inverse introspection and in-memory targets -----------------------------------------

/// `main.branches.create!`, then `topic = feature.branches.build`: the built branch's parent is `feature`, whose parent is `main` (`:854`).
#[tokio::test]
async fn associations__inverse_associations__test_recursive_model_has_many_inversing() {
    use loco_orm_conformance::ar::assoc::xi::XiBranch;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let main = XiBranch::new().create().on(&tx).await.unwrap();
    let feature = main
        .assoc(XiBranch::branches)
        .create(XiBranch::new())
        .on(&tx)
        .await
        .unwrap();
    let mut branches = feature.assoc(XiBranch::branches).collection();
    let topic = branches.build(XiBranch::new());
    // `topic.branch` is `feature`, `.branch` is `main`.
    let parent = topic.owner::<XiBranch>().unwrap();
    // The id is a sequence's state (Rails does not flag it volatile): compared masked.
    loco_orm_conformance::oracle::check_sequence_ids(
        "L854",
        &parent
            .related(XiBranch::branch)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap(),
        "id",
    );
}

/// `interest.build_human`: the parent's `interests` holds the interest before and after the save (`:919`, `:921`).
#[tokio::test]
async fn associations__inverse_associations__test_building_has_many_parent_association_inverses_one_record(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let graph = Graph::create(Interest::new()).belongs_to(Interest::human, Human::new());
    check(
        "L919",
        &i64::try_from(graph.inverse_size(Interest::human)).unwrap(),
    );
    let interest = graph.save().on(&tx).await.unwrap();
    let human = interest
        .related(Interest::human)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L921",
        &human
            .assoc(Human::interests)
            .load()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
}

/// `Cpk::Order.new(book: book)`: the book's `order` is set by the inverse, so it is loaded (`:635`).
/// Rails asks the book it built and saved; here the graph of the order that is given the book answers, and the save is another graph,
/// from the author, whose stored book has the order.
#[tokio::test]
async fn associations__inverse_associations__test_inverse_should_be_set_on_composite_primary_key_child(
) {
    use loco_orm_conformance::ar::assoc::xi::{XiAuthor, XiBook, XiOrder};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let order = Graph::create(
        XiOrder::new()
            .set(XiOrder::shop_id, 0)
            .set(XiOrder::status, "paid"),
    )
    .has_one(
        XiOrder::book,
        XiBook::new()
            .set(XiBook::id, 1)
            .set(XiBook::title, "The Rails Way"),
    );
    check("L635", &order.inverse_loaded(XiOrder::book));
    // The save: author, then the book, whose autosaved order is written first and keys the book.
    let book = Graph::create(
        XiBook::new()
            .set(XiBook::id, 1)
            .set(XiBook::title, "The Rails Way"),
    )
    .belongs_to(
        XiBook::order,
        XiOrder::new()
            .set(XiOrder::shop_id, 0)
            .set(XiOrder::status, "paid"),
    );
    let author = Graph::create(XiAuthor::new().set(XiAuthor::name, "John"))
        .has_many(XiAuthor::books, book)
        .save()
        .on(&tx)
        .await
        .unwrap();
    let saved = author
        .related(XiAuthor::books)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check_order_of(&saved, &tx).await;
}

async fn check_order_of(book: &loco_orm_conformance::ar::assoc::xi::XiBook, tx: &impl Executor) {
    use loco_orm_conformance::ar::assoc::xi::XiBook;
    let order = book
        .related(XiBook::order)
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap();
    if order.status.as_deref() != Some("paid") {
        panic!("the saved book's order is not the one built");
    }
}
