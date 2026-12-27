//! Rows of unit AU (D209) that need a record marked for destruction in a graph being built;
//! ported in unit NQ (D264): `Graph::mark_for_destruction`, `validate_presence_of` and
//! `validate_absence_of` (a record marked for destruction is not counted).
#![allow(non_snake_case)]
use loco_orm::Graph;
use loco_orm_conformance::ar::assoc::nq::{NqBoy, NqBoyFace, NqBoyInterest};
use loco_orm_conformance::ar::va::{VaReply, VaTopicSaving};
use loco_orm_conformance::prelude::*;

/// A boy with two interests built on it (`boy.interests << [i1, i2]`), the first and the second
/// marked for destruction as asked.
macro_rules! boy_with_interests {
    ($first:expr, $second:expr) => {{
        let draft = |marked: bool| {
            let draft = Graph::create(NqBoyInterest::new());
            if marked {
                draft.mark_for_destruction()
            } else {
                draft
            }
        };
        Graph::create(NqBoy::new())
            .has_many(NqBoy::interests, draft($first))
            .has_many(NqBoy::interests, draft($second))
    }};
}

#[tokio::test]
async fn validations__absence_validation__test_has_one_marked_for_destruction() {
    let _cx = Cx::new(&[]).await;
    // `validates_absence_of :face`; `boy_klass.new(face: Face.new)`.
    let boy = Graph::create(NqBoy::new()).has_one(NqBoy::face, NqBoyFace::new());
    let verdict = boy.validate_absence_of(NqBoy::face);
    check("L27", &verdict.is_ok());
    // "should only add one error"
    check(
        "L28",
        &verdict
            .as_ref()
            .err()
            .map_or(0, |e| e.on_relation(NqBoy::face).count()),
    );
    // `boy.face.mark_for_destruction`
    let marked = Graph::create(NqBoy::new()).has_one(
        NqBoy::face,
        Graph::create(NqBoyFace::new()).mark_for_destruction(),
    );
    check("L31", &marked.validate_absence_of(NqBoy::face).is_ok());
}

#[tokio::test]
async fn validations__absence_validation__test_has_many_marked_for_destruction() {
    let _cx = Cx::new(&[]).await;
    // `validates_absence_of :interests`; `boy.interests << [i1, i2]`.
    check(
        "L41",
        &boy_with_interests!(false, false)
            .validate_absence_of(NqBoy::interests)
            .is_ok(),
    );
    // `i1.mark_for_destruction`: one is left.
    check(
        "L44",
        &boy_with_interests!(true, false)
            .validate_absence_of(NqBoy::interests)
            .is_ok(),
    );
    // `i2.mark_for_destruction`
    check(
        "L47",
        &boy_with_interests!(true, true)
            .validate_absence_of(NqBoy::interests)
            .is_ok(),
    );
}

#[tokio::test]
async fn validations__association_validation__test_validates_associated_marked_for_destruction() {
    let _cx = Cx::new(&[]).await;
    // `Topic.validates_associated(:replies)`, `Reply.validates_presence_of(:content)`;
    // `t.replies << Reply.new`: the reply has no content.
    let topic = |marked: bool| {
        let reply = Graph::create(VaReply::new());
        let reply = if marked {
            reply.mark_for_destruction()
        } else {
            reply
        };
        Graph::create(VaTopicSaving::new()).has_many(VaTopicSaving::replies, reply)
    };
    check("L45", &topic(false).validate().is_err());
    // `t.replies.first.mark_for_destruction`
    check("L47", &topic(true).validate().is_ok());
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_has_one() {
    let _cx = Cx::new(&[]).await;
    // `Boy.validates_presence_of(:face)`; `b = Boy.new`: no face is invalid, and "should only add one error".
    let verdict = Graph::create(NqBoy::new()).validate_presence_of(NqBoy::face);
    check("L27", &verdict.is_err());
    check(
        "L28",
        &verdict
            .as_ref()
            .err()
            .map_or(0, |e| e.on_relation(NqBoy::face).count()),
    );
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_has_one_marked_for_destruction(
) {
    let _cx = Cx::new(&[]).await;
    // `Boy.validates_presence_of(:face)`; `b.face = f`.
    let boy = Graph::create(NqBoy::new()).has_one(NqBoy::face, NqBoyFace::new());
    check("L36", &boy.validate_presence_of(NqBoy::face).is_ok());
    // `f.mark_for_destruction`
    let marked = Graph::create(NqBoy::new()).has_one(
        NqBoy::face,
        Graph::create(NqBoyFace::new()).mark_for_destruction(),
    );
    check("L39", &marked.validate_presence_of(NqBoy::face).is_err());
}

#[tokio::test]
async fn validations__presence_validation__test_validates_presence_of_has_many_marked_for_destruction(
) {
    let _cx = Cx::new(&[]).await;
    // `Boy.validates_presence_of(:interests)`; `b.interests << [i1, i2]`.
    check(
        "L46",
        &boy_with_interests!(false, false)
            .validate_presence_of(NqBoy::interests)
            .is_ok(),
    );
    // `i1.mark_for_destruction`
    check(
        "L49",
        &boy_with_interests!(true, false)
            .validate_presence_of(NqBoy::interests)
            .is_ok(),
    );
    // `i2.mark_for_destruction`
    check(
        "L52",
        &boy_with_interests!(true, true)
            .validate_presence_of(NqBoy::interests)
            .is_err(),
    );
}
