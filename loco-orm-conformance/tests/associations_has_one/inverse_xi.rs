//! `inverse_associations_test.rb` rows reopened by unit XI in the sprint (D2813): the parent a built child
//! holds, the inversed target a key change drops, and the inversed record a save keeps (no reload).
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::i1::{Human, Interest};
use loco_orm_conformance::ar::assoc::xi::{
    SelfComment, XiAhFace, XiAhHuman, XiStaleFace, XiStaleHuman, XiStalePost, XiStalePostComment,
};
use loco_orm_conformance::fixtures::comments;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture;

const FIXTURES: &[&str] = &["humans", "faces", "interests"];

/// `Human.first`.
async fn first_human(tx: &Transaction<'_>) -> Human {
    Human::query()
        .order(Human::id.asc())
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_within_create_block_of_new_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    // `human.interests.create do |i| .. end`: inside the block the new child already points at its owner.
    let mut interests = human.assoc(Human::interests).collection();
    let held = interests.build(Interest::new()).owner() == Some(&human);
    check_held("L522", &["assert"], held);
    interests.save_built().on(&tx).await.unwrap();
    let created = human
        .related(Human::interests)
        .order(Interest::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L524",
        &["assert"],
        created.is_some_and(|i| i.human() == Some(&human)),
    );
}

#[tokio::test]
async fn associations__inverse_associations__test_parent_instance_should_be_shared_within_build_block_of_new_child(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = first_human(&tx).await;
    // `human.interests.build do |i| .. end`: there is no block; the new child holds its owner as soon as it is built.
    let mut interests = human.assoc(Human::interests).collection();
    let held = interests.build(Interest::new()).owner() == Some(&human);
    check_held("L530", &["assert"], held);
    let built = interests.built();
    check_held(
        "L532",
        &["assert"],
        built.len() == 1 && built[0].owner() == Some(&human),
    );
}

#[tokio::test]
async fn associations__inverse_associations__test_changing_the_association_id_makes_the_inversed_association_target_stale(
) {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let posts = XiStalePost::query()
        .order(XiStalePost::id.asc())
        .limit(2)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (post1, post2) = (&posts[0], &posts[1]);
    let comment = post1
        .related(XiStalePost::comments)
        .order(XiStalePostComment::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // The comment read through `post1.comments` holds `post1` as its post, with no query of its own.
    check("L711", &comment.post());
    // `comment.update!(post_id: post2.id)`: the update answers a plain comment, so the inversed `post1`
    // cannot survive the key change; reading `post` again reads `post2`.
    let updated = comment
        .change()
        .set(XiStalePostComment::post_id, post2.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L715",
        &updated
            .related(XiStalePostComment::post)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
}

/// Whether a captured save read nothing back (no `SELECT`): the inversed record is the one in hand.
fn no_reload(sql: &loco_orm_conformance::sql::Sql) -> bool {
    !sql.statements
        .iter()
        .any(|s| s.trim_start().to_ascii_uppercase().starts_with("SELECT"))
}

#[tokio::test]
async fn associations__inverse_associations__test_inversed_instance_should_not_be_reloaded_after_stale_state_changed(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `new_human.face = face`, then `new_human.save!`: the face's human is the human the save wrote.
    let human = loco_orm::Sibling::<XiStaleHuman>::new();
    let graph = Graph::create(XiStaleHuman::new())
        .saved_into(&human)
        .has_one(XiStaleHuman::face, XiStaleFace::new());
    let inversed = graph.inverse_loaded(XiStaleHuman::face);
    let (saved, sql) = capture(graph.save().on(&tx)).await;
    saved.unwrap();
    check("L980", &human.get().filter(|_| inversed && no_reload(&sql)));
}

#[tokio::test]
async fn associations__inverse_associations__test_inversed_instance_should_not_be_reloaded_after_stale_state_changed_with_validation(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Face.new(human: Human.new).save!`.
    let human = loco_orm::Sibling::<XiStaleHuman>::new();
    let graph = Graph::create(XiStaleFace::new()).belongs_to(
        XiStaleFace::human,
        Graph::create(XiStaleHuman::new()).saved_into(&human),
    );
    let (saved, sql) = capture(graph.save().on(&tx)).await;
    let face = saved.unwrap();
    let linked = face.human_id == human.get().map(|h| h.id);
    check("L990", &human.get().filter(|_| linked && no_reload(&sql)));
}

#[tokio::test]
async fn associations__inverse_associations__test_inversed_instance_should_load_after_autosave_if_it_is_not_already_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = XiAhHuman::new().create().on(&tx).await.unwrap();
    let face = human
        .assoc(XiAhHuman::autosave_face)
        .create(XiAhFace::new())
        .on(&tx)
        .await
        .unwrap();
    // `human.autosave_face.reload`: the face no longer holds its human.
    let face = face.reload().on(&tx).await.unwrap();
    let saved = loco_orm::Sibling::<XiAhFace>::new();
    Graph::of(&human)
        .has_one(
            XiAhHuman::autosave_face,
            Graph::update(face.change().set(XiAhFace::description, "new description"))
                .saved_into(&saved),
        )
        .save()
        .on(&tx)
        .await
        .unwrap();
    // `human.autosave_face` is the face the save wrote.
    let face = saved.get().unwrap();
    let held = face.related(XiAhFace::autosave_human).first().on(&tx).await;
    let held: Option<XiAhHuman> = held.unwrap().map(|human| (*human).clone());
    check("L1001", &held);
}

#[tokio::test]
async fn associations__inverse_associations__test_inverse_works_when_the_association_self_references_the_same_object(
) {
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let mut comment = SelfComment::find(comments::GREETINGS)
        .on(&tx)
        .await
        .unwrap();
    SelfComment::new()
        .set(SelfComment::parent_id, comment.id)
        .set(SelfComment::post_id, comment.post_id)
        .set(SelfComment::body, "New Comment")
        .create()
        .on(&tx)
        .await
        .unwrap();
    comment.body = "OMG".to_owned();
    let child = comment
        .related(SelfComment::children)
        .order(SelfComment::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // The child's parent is the comment in hand, with the body that was never saved.
    check("L703", &child.parent().map(|parent| parent.body.clone()));
}
