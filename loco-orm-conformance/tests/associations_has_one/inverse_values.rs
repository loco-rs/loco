//! `inverse_associations_test.rb`: the rows that share one Ruby object between a parent and a child
//! made, replaced or added through an association. Each ports the assertions before the first
//! change: the child knows its parent, and both sides read the same values. The assertions after a
//! change (`human.name = "Bongo"`, then `face.human.name`) assert that the two are one object; a
//! row here is a value, and `tests/ui/associations__inverse_associations__*` shows that the change
//! through the other side does not compile.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::i1::{
    Bulb, Car, Comment, Face, FacePolymorphicHuman, FacePolymorphicHumanRecord, Human, Interest,
    Rating,
};
use loco_orm_conformance::ar::assoc::xi::{PHuman, PInterest, PInterestHumanRecord};
use loco_orm_conformance::fixtures::{faces, humans, interests};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

use super::not_shared;

const FIXTURES: &[&str] = &["humans", "faces", "interests"];
const TOPIC: &str = "Industrial Revolution Re-enactment";

/// `Human.first`.
async fn first_human(tx: &Transaction<'_>) -> Human {
    Human::query().first().on(tx).await.unwrap().unwrap()
}

/// `face.human`.
async fn human_of_face(face: &Face, tx: &Transaction<'_>) -> Option<Human> {
    let human = face.related(Face::human).unloaded();
    human.first().on(tx).await.unwrap()
}

/// `interest.human`.
async fn human_of_interest(interest: &Interest, tx: &Transaction<'_>) -> Option<Human> {
    let human = interest.related(Interest::human).unloaded();
    human.first().on(tx).await.unwrap()
}

/// `assert_not_nil child.human` and `assert_equal human.name, child.human.name`.
fn check_parent(not_nil: &str, name: &str, human: &Human, held: Option<Human>) {
    check_held(
        not_nil,
        &["refute_nil"],
        held.as_ref().is_some_and(|h| h.id == human.id),
    );
    check(name, &held.unwrap().name);
}

/// `face.human.face`: the face the human was loaded through.
async fn face_of_its_human(face: &Face, tx: &Transaction<'_>) -> (Option<Id<Human>>, Face) {
    let face = Face::query()
        .includes(Face::human)
        .find(face.id)
        .on(tx)
        .await
        .unwrap();
    let human = face.human().unwrap();
    let held = human.face().unwrap();
    (Some(human.id), held.clone())
}

// ---- AutomaticInverseFindingTests ---------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_has_one_and_belongs_to_automatic_inverse_shares_objects(
) {
    let cx = Cx::new(&["cars"]).await;
    let tx = cx.tx().await;
    // `Bulb.create!(car: Car.first)`; `car.bulb` is that bulb.
    let car = Car::query().first().on(&tx).await.unwrap().unwrap();
    let bulb = Bulb::new()
        .set(Bulb::car_id, Some(car.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let held = car.related(Car::bulb).first().on(&tx).await.unwrap();
    let held = held.filter(|b| b.id == bulb.id && b.car_id == Some(car.id));
    let row = held.map(|b| loco_orm_conformance::ser::record::<Bulb>(&b));
    loco_orm_conformance::oracle::check_row("L167", row.as_ref());
    not_shared(&["L170", "L173"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_has_many_and_belongs_to_automatic_inverse_shares_objects_on_rating(
) {
    let cx = Cx::new(&["ratings", "comments"]).await;
    let tx = cx.tx().await;
    // `Rating.create!(comment: Comment.first)`
    let comment = Comment::query().first().on(&tx).await.unwrap().unwrap();
    let rating = comment
        .assoc(Comment::ratings)
        .create(Rating::new())
        .on(&tx)
        .await
        .unwrap();
    let held = rating.related(Rating::comment).first().on(&tx).await;
    let held = held.unwrap().unwrap();
    check_held(
        "L180",
        &["assert_equal"],
        held.id == comment.id && held.body == comment.body,
    );
    not_shared(&["L183", "L186"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_has_many_and_belongs_to_automatic_inverse_shares_objects_on_comment(
) {
    let cx = Cx::new(&["ratings", "comments"]).await;
    let tx = cx.tx().await;
    // `rating = Rating.create!; rating.comment = Comment.first`; the setter saves here.
    let rating = Rating::new().create().on(&tx).await.unwrap();
    if rating.comment_id.is_some() {
        panic!("the rating starts without a comment");
    }
    let comment = Comment::query().first().on(&tx).await.unwrap().unwrap();
    let rating = rating
        .assoc(Rating::comment)
        .set(&comment)
        .on(&tx)
        .await
        .unwrap();
    let held = rating.related(Rating::comment).first().on(&tx).await;
    let held = held.unwrap().unwrap();
    check_held(
        "L194",
        &["assert_equal"],
        held.id == comment.id && held.body == comment.body,
    );
    not_shared(&["L197", "L200"]);
}

// ---- InverseHasOneTests -------------------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_newly_built_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    // `human.build_face(description: "haunted")`: the new face names its human before a save.
    let face = human
        .assoc(Human::face)
        .build(Face::new().set(Face::description, "haunted"));
    let held = Human::find(face.get(Face::human_id).unwrap()).on(&tx).await;
    check_parent("L358", "L359", &human, held.ok());
    not_shared(&["L361", "L363"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_newly_created_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    let face = human
        .assoc(Human::face)
        .create(Face::new().set(Face::description, "haunted"))
        .on(&tx)
        .await
        .unwrap();
    check_parent("L369", "L370", &human, human_of_face(&face, &tx).await);
    not_shared(&["L372", "L374"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_newly_created_child_via_bang_method(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    // `create_face!`: `create` answers a `Result`, so it is both forms.
    let face = human
        .assoc(Human::face)
        .create(Face::new().set(Face::description, "haunted"))
        .on(&tx)
        .await
        .unwrap();
    check_parent("L380", "L381", &human, human_of_face(&face, &tx).await);
    not_shared(&["L383", "L385"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_replaced_via_accessor_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    // `human.face = Face.new(description: "haunted")`
    let face = human
        .assoc(Human::face)
        .set_new(Face::new().set(Face::description, "haunted"))
        .on(&tx)
        .await
        .unwrap();
    check_parent("L392", "L393", &human, human_of_face(&face, &tx).await);
    not_shared(&["L395", "L397"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_child_instance_should_be_shared_with_replaced_via_accessor_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Face.create!(description: "haunted", human: Human.last)`, then `face.human = Human.first`;
    // the setter saves here.
    let last = Human::query().last().on(&tx).await.unwrap().unwrap();
    let face = Face::new()
        .set(Face::description, "haunted")
        .set(Face::human_id, Some(last.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let human = first_human(&tx).await;
    if last.id == human.id {
        panic!("the two humans differ");
    }
    let face = face.assoc(Face::human).set(&human).on(&tx).await.unwrap();
    let (parent, held) = face_of_its_human(&face, &tx).await;
    check_held(
        "L404",
        &["assert_equal"],
        parent == Some(human.id) && held.id == face.id,
    );
    check("L405", &held.description);
    not_shared(&["L407", "L409"]);
}

// ---- InverseHasManyTests ------------------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_newly_block_style_built_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    // `human.interests.build { |ii| ii.topic = ".." }`: the values are in the shape.
    let interest = human
        .assoc(Human::interests)
        .build(Interest::new().set(Interest::topic, TOPIC));
    check("L487", &interest.get(Interest::topic));
    let held = Human::find(interest.get(Interest::human_id).unwrap())
        .on(&tx)
        .await;
    check_parent("L488", "L489", &human, held.ok());
    not_shared(&["L491", "L493"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_newly_created_via_bang_method_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    let interest = human
        .assoc(Human::interests)
        .create(Interest::new().set(Interest::topic, TOPIC))
        .on(&tx)
        .await
        .unwrap();
    let held = human_of_interest(&interest, &tx).await;
    check_parent("L499", "L500", &human, held);
    not_shared(&["L502", "L504"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_newly_block_style_created_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    let interest = human
        .assoc(Human::interests)
        .create(Interest::new().set(Interest::topic, TOPIC))
        .on(&tx)
        .await
        .unwrap();
    check("L510", &interest.topic);
    let held = human_of_interest(&interest, &tx).await;
    check_parent("L511", "L512", &human, held);
    not_shared(&["L514", "L516"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_poked_in_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::find(humans::GORDON).on(&tx).await.unwrap();
    // `human.interests << Interest.create(topic: "..")`
    let interest = Interest::new()
        .set(Interest::topic, TOPIC)
        .create()
        .on(&tx)
        .await
        .unwrap();
    if interest.human_id.is_some() {
        panic!("the interest starts without a human");
    }
    let interest = human
        .assoc(Human::interests)
        .push(&interest)
        .on(&tx)
        .await
        .unwrap();
    let held = human_of_interest(&interest, &tx).await;
    check_parent("L539", "L540", &human, held);
    not_shared(&["L542", "L544"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_with_replaced_via_accessor_children(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    // `human.interests = [Interest.new(topic: "..")]`
    human
        .assoc(Human::interests)
        .replace_with(&[], [Interest::new().set(Interest::topic, TOPIC)])
        .on(&tx)
        .await
        .unwrap();
    let mut held = human.related(Human::interests).all().on(&tx).await.unwrap();
    if held.len() != 1 {
        panic!("the human holds one interest");
    }
    let interest = held.remove(0);
    if interest.topic.as_deref() != Some(TOPIC) {
        panic!("the interest held is the new one");
    }
    let held = human_of_interest(&interest, &tx).await;
    check_parent("L551", "L552", &human, held);
    not_shared(&["L554", "L556"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_find_child_instance_using_child_instance_id_when_created(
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
    // `human.equal?(human.interests.first.human)`: the interest holds the human it was read
    // through; `equal?` of two values is that they are the same record.
    let first = human.related(Human::interests).first().on(&tx).await;
    let first = first.unwrap().unwrap();
    check_held("L593", &["assert"], *first.human().unwrap() == human);
    let found = human
        .related(Human::interests)
        .find(interest.id)
        .on(&tx)
        .await
        .unwrap();
    check_held("L594", &["assert"], *found.human().unwrap() == human);
    check("L596", &found.human().unwrap().name);
    not_shared(&["L598", "L600"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_child_instance_should_point_to_parent_without_saving(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let interest = Interest::new()
        .set(Interest::topic, TOPIC)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let before = Human::query().count().on(&tx).await.unwrap();
    // `human = Human.new; human.interests << interest`: the new human holds the interest, and
    // neither is written until the human is saved.
    let human = Graph::create(Human::new()).has_many(Human::interests, Graph::of(&interest));
    check_held(
        "L670",
        &["refute_nil"],
        human.attached(Human::interests) == 1,
    );
    let stored = interest.reload().on(&tx).await.unwrap();
    let after = Human::query().count().on(&tx).await.unwrap();
    check_held(
        "L675",
        &["refute_predicate"],
        stored.human_id.is_none() && after == before,
    );
    not_shared(&["L673"]);
}

// ---- InverseBelongsToTests ----------------------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_child_instance_should_be_shared_with_newly_built_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `faces(:trusting).build_human(name: "Charles")`; `human.face` is read once both are saved.
    let face = Face::find(faces::TRUSTING).on(&tx).await.unwrap();
    Graph::of(&face)
        .belongs_to(
            Face::human,
            Graph::create(Human::new().set(Human::name, "Charles")),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    let (parent, held) = face_of_its_human(&face, &tx).await;
    check_held(
        "L753",
        &["refute_nil"],
        parent != face.human_id && held.id == face.id,
    );
    check("L754", &held.description);
    not_shared(&["L756", "L758"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_child_instance_should_be_shared_with_newly_created_parent(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let face = Face::find(faces::TRUSTING).on(&tx).await.unwrap();
    // `face.create_human(name: "Charles")`
    let (face, human) = face
        .assoc(Face::human)
        .create(Human::new().set(Human::name, "Charles"))
        .on(&tx)
        .await
        .unwrap();
    let held = human.related(Human::face).first().on(&tx).await.unwrap();
    check_held(
        "L764",
        &["refute_nil"],
        held.as_ref().is_some_and(|f| f.id == face.id),
    );
    check("L765", &held.unwrap().description);
    not_shared(&["L767", "L769"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_should_try_to_set_inverse_instances_when_the_inverse_is_a_has_many(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let interest = Interest::find(interests::TRAINSPOTTING)
        .on(&tx)
        .await
        .unwrap();
    let human = human_of_interest(&interest, &tx).await.unwrap();
    let held = human.related(Human::interests).all().on(&tx).await.unwrap();
    check_held("L789", &["refute_nil"], !held.is_empty());
    let iz = held.iter().find(|i| i.id == interest.id);
    check_held("L791", &["refute_nil"], iz.is_some());
    check("L792", &iz.unwrap().topic);
    not_shared(&["L794", "L796"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_child_instance_should_be_shared_with_replaced_via_accessor_parent_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Face.first.human = Human.new`; `human.face` is read once both are saved.
    let face = Face::query().first().on(&tx).await.unwrap().unwrap();
    Graph::of(&face)
        .belongs_to(Face::human, Graph::create(Human::new()))
        .save()
        .on(&tx)
        .await
        .unwrap();
    let (parent, held) = face_of_its_human(&face, &tx).await;
    check_held(
        "L894",
        &["refute_nil"],
        parent != face.human_id && held.id == face.id,
    );
    check("L895", &held.description);
    not_shared(&["L897", "L899"]);
}

// ---- InversePolymorphicBelongsToTests -----------------------------------------------------

#[tokio::test]
async fn associations__inverse_associations__test_child_instance_should_be_shared_with_replaced_via_accessor_parent_3(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let face = Face::query()
        .includes(Face::polymorphic_human)
        .find(faces::CONFUSED)
        .on(&tx)
        .await
        .unwrap();
    let Some(FacePolymorphicHumanRecord::Human(old)) = face.polymorphic_human() else {
        panic!("the confused face has a human");
    };
    check_held("L961", &["refute_nil"], old.id == Id::new(humans::GORDON));
    // `face.polymorphic_human = Human.new`; the new human is saved to be pointed at.
    let human = Human::new().create().on(&tx).await.unwrap();
    face.change()
        .set(
            Face::polymorphic_human,
            Some(FacePolymorphicHuman::Human(human.id)),
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    let held = human.related(Human::polymorphic_face).first().on(&tx).await;
    check("L964", &held.unwrap().unwrap().description);
    not_shared(&["L966", "L968"]);
}

#[tokio::test]
async fn associations__inverse_associations__test_with_has_many_inversing_should_try_to_set_inverse_instances_when_the_inverse_is_a_has_many_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let interest = PInterest::query()
        .includes(PInterest::polymorphic_human)
        .find(interests::LLAMA_WRANGLING)
        .on(&tx)
        .await
        .unwrap();
    let Some(PInterestHumanRecord::PHuman(human)) = interest.polymorphic_human() else {
        panic!("the interest has a human");
    };
    let held = human.related(PHuman::polymorphic_interests).all();
    let held = held.on(&tx).await.unwrap();
    check_held("L1021", &["refute_nil"], !held.is_empty());
    let iz = held.iter().find(|i| i.id == interest.id);
    check_held("L1023", &["refute_nil"], iz.is_some());
    check("L1024", &iz.unwrap().topic);
    not_shared(&["L1026", "L1028"]);
}
