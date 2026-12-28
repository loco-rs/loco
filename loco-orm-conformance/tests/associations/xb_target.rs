//! `associations_test.rb` target-merging rows (unit XB, sprint). Rails keeps created records in a
//! collection's in-memory target and merges them with what the query finds; here the collection is a
//! `Collection`, whose reads must give what that merge gives: a record the scope does not match is
//! not in the collection, and one that starts or stops matching is.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::eg::EgMember;
use loco_orm_conformance::ar::ij::{Author, Post};
use loco_orm_conformance::ar::na::Membership;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "posts",
    "comments",
    "members",
    "memberships",
];

async fn blarpy(tx: &Transaction<'_>) -> EgMember {
    EgMember::query()
        .filter(EgMember::name.eq("Blarpy Winkup"))
        .first()
        .on(tx)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn associations__test_target_merging_ignores_persisted_in_memory_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1).on(&tx).await.unwrap();
    let thinking = Post::find(2).on(&tx).await.unwrap();
    let posts = david.assoc(Author::thinking_posts);
    let mut target = posts.collection();
    check("L689", &posts.contains(&thinking).on(&tx).await.unwrap());
    // `david.thinking_posts.create!(title: "Something else entirely", ..)`: the scope does not match it.
    let other = posts
        .create(
            Post::new()
                .set(Post::title, "Something else entirely")
                .set(Post::body, "Does not matter."),
        )
        .on(&tx)
        .await
        .unwrap();
    target.append(other);
    check("L693", &target.size().on(&tx).await.unwrap());
    check("L694", &target.load().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__test_target_merging_ignores_persisted_in_memory_records_when_loaded_records_are_empty(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = blarpy(&tx).await;
    let favorites = member.assoc(EgMember::favorite_memberships);
    let mut target = favorites.collection();
    check_held(
        "L699",
        &["assert_empty"],
        target.empty().on(&tx).await.unwrap(),
    );
    // `member.favorite_memberships.create!` is a favorite; `update!(favorite: false)` is not.
    let membership = favorites.create(Membership::new()).on(&tx).await.unwrap();
    target.append(membership.clone());
    membership
        .change()
        .set(Membership::favorite, false)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check("L704", &target.load().on(&tx).await.unwrap().to_vec());
}

#[tokio::test]
async fn associations__test_target_merging_recognizes_updated_in_memory_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = blarpy(&tx).await;
    let membership = Membership::new()
        .set(Membership::member_id, Some(Id::new(member.id.into_inner())))
        .set(Membership::favorite, false)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut target = member.assoc(EgMember::favorite_memberships).collection();
    check_held(
        "L711",
        &["assert_empty"],
        target.empty().on(&tx).await.unwrap(),
    );
    membership
        .change()
        .set(Membership::favorite, true)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L715",
        &["refute_empty"],
        !target.load().on(&tx).await.unwrap().is_empty(),
    );
}

#[tokio::test]
async fn associations__test_size_differentiates_between_new_and_persisted_in_memory_records_when_loaded_records_are_empty(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = blarpy(&tx).await;
    let favorites = member.assoc(EgMember::favorite_memberships);
    let mut target = favorites.collection();
    check_held(
        "L720",
        &["assert_empty"],
        target.empty().on(&tx).await.unwrap(),
    );
    // `member.favorite_memberships.create!` is a favorite; `update!(favorite: false)` is not.
    let membership = favorites.create(Membership::new()).on(&tx).await.unwrap();
    target.append(membership.clone());
    membership
        .change()
        .set(Membership::favorite, false)
        .update()
        .on(&tx)
        .await
        .unwrap();
    // The size is asked twice: before the collection is loaded and after.
    check("L728", &target.size().on(&tx).await.unwrap());
    target.load().on(&tx).await.unwrap();
    check("L729", &target.size().on(&tx).await.unwrap());
}

// ---- built records that a load keeps (Graph::load_target, unit XB, sprint) ------------------------------
//
// Rails' `post.comments.build` puts a new record in the collection's target; a later load or preload
// merges it with the rows instead of dropping it (`merge_target_lists`). Here the built record lives
// in the `Graph` of its owner, and `load_target` is that merge.

use loco_orm::write::{Destroy, Graph};
use loco_orm_conformance::ar::assoc::a2::{Ship, ShipPart};
use loco_orm_conformance::ar::assoc::ck::{CkBlogPost, CkComment};
use loco_orm_conformance::ar::assoc::f1::{Author as FAuthor, Comment as FComment, Post as FPost};
use loco_orm_conformance::ar::kq::{KqBook, KqOrder};
use loco_orm_conformance::sql::capture_counted;

/// Whether the loaded target is exactly one record that was built, the one with this text in `column`.
fn only<T, C>(target: &loco_orm::write::LoadedTarget<'_, T>, column: C, text: &str) -> bool
where
    T: Model,
    C: loco_orm::model::Column<Model = T, Type = String>,
{
    let held: Vec<_> = target.built.iter().map(|a| a.get(column)).collect();
    target.len() == 1 && held == [Some(text.to_owned())]
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_keep_child_records_marked_for_destruction(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let ship = Ship::new()
        .set(Ship::name, "The good ship Dollypop")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let part = ship
        .related(Ship::plain_parts)
        .create(ShipPart::new().set(ShipPart::name, "Mast"))
        .on(&tx)
        .await
        .unwrap();
    // `part.mark_for_destruction`, then `ship.parts[0]` loads the target: the mark is kept.
    let held = Graph::of(&ship).has_many(Ship::plain_parts, Destroy(part));
    let loaded = held.load_target(Ship::plain_parts).on(&tx).await.unwrap();
    check(
        "L77/0:assert",
        &loaded.stored.first().is_some_and(|(_, marked)| *marked),
    );
}

#[tokio::test]
async fn associations__test_preload_keeps_built_has_many_records_no_ops() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `post = Post.new; comment = post.comments.build`, then a preload: nothing is read.
    let (same, sql, control) = Box::pin(capture_counted(async {
        let post = Graph::create(FPost::new()).has_many(
            FPost::comments,
            FComment::new().set(FComment::body, "built"),
        );
        let loaded = post.load_target(FPost::comments).on(&tx).await.unwrap();
        // `assert_equal [comment], post.comments.to_a`
        only(&loaded, FComment::body, "built")
    }))
    .await;
    check("L1577/1:assert", &same);
    check(
        "L1577/3:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_preload_keeps_built_has_many_records_with_composite_key_no_ops() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (same, sql, control) = capture_counted(async {
        let order = Graph::create(KqOrder::new())
            .has_many(KqOrder::books, KqBook::new().set(KqBook::title, "built"));
        let loaded = order.load_target(KqOrder::books).on(&tx).await.unwrap();
        only(&loaded, KqBook::title, "built")
    })
    .await;
    check("L1588/1:assert", &same);
    check(
        "L1588/3:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_preload_keeps_built_has_many_records_after_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = FPost::query()
        .filter(FPost::title.eq("Welcome to the weblog"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `post = posts(:welcome); comment = post.comments.build`, then a preload: one query, and the
    // target holds the stored rows and the built record.
    let (included, sql, control) = Box::pin(capture_counted(async {
        let held = Graph::of(&post).has_many(
            FPost::comments,
            FComment::new().set(FComment::body, "built"),
        );
        let loaded = held.load_target(FPost::comments).on(&tx).await.unwrap();
        // `assert_includes post.comments.to_a, comment`, beside the stored rows.
        let built: Vec<_> = loaded.built.iter().map(|c| c.get(FComment::body)).collect();
        !loaded.stored.is_empty() && built == [Some("built".to_owned())]
    }))
    .await;
    check(
        "L1599/4:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check("L1599/1:assert", &included);
}

#[tokio::test]
async fn associations__test_preload_keeps_built_belongs_to_records_no_ops() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (built, sql, control) = Box::pin(capture_counted(async {
        let post = Graph::create(FPost::new())
            .belongs_to(FPost::author, FAuthor::new().set(FAuthor::name, "built"));
        let target = post.load_target(FPost::author).on(&tx).await.unwrap();
        only(&target, FAuthor::name, "built")
    }))
    .await;
    check("L1611/1:assert", &built);
    check(
        "L1611/3:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_preload_keeps_built_belongs_to_records_after_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = FPost::find(Id::new(1)).on(&tx).await.unwrap();
    // `post = posts(:welcome); author = post.build_author`: the relation is loaded as built, so a
    // preload reads nothing.
    let (built, sql, control) = Box::pin(capture_counted(async {
        let held =
            Graph::of(&post).belongs_to(FPost::author, FAuthor::new().set(FAuthor::name, "built"));
        let target = held.load_target(FPost::author).on(&tx).await.unwrap();
        // `assert_same author, post.author`: the target is the one record that was built.
        only(&target, FAuthor::name, "built")
    }))
    .await;
    check("L1622/1:assert", &built);
    check(
        "L1622/3:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_preload_with_unpersisted_records_with_composite_foreign_key_no_ops() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let ((with, without), sql, control) = Box::pin(capture_counted(async {
        let with = Graph::create(KqBook::new())
            .belongs_to(KqBook::order, KqOrder::new().set(KqOrder::status, "built"));
        let without = Graph::create(KqBook::new());
        (
            only(
                &with.load_target(KqBook::order).on(&tx).await.unwrap(),
                KqOrder::status,
                "built",
            ),
            without
                .load_target(KqBook::order)
                .on(&tx)
                .await
                .unwrap()
                .len(),
        )
    }))
    .await;
    check("L1458/1:assert", &with);
    check("L1458/2:assert_nil", &(without > 0).then_some(without));
    check(
        "L1458/5:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_preload_loaded_belongs_to_association_with_composite_foreign_key() {
    let cx = Cx::new(&["sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    // `comment.blog_post` loads it; a preload over the loaded comment reads nothing.
    let comment = CkComment::query()
        .includes(CkComment::blog_post)
        .find(Id::new(798_232_039))
        .on(&tx)
        .await
        .unwrap();
    let held = comment.blog_post().map(|p| p.id);
    let (rows, sql, control) = Box::pin(capture_counted(async {
        Preloader::spec(CkComment::blog_post)
            .over(vec![Row::Loaded(comment)])
            .run()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check(
        "L1507/0:assert",
        &(held.is_some() && rows[0].blog_post().map(|p| p.id) == held),
    );
    check(
        "L1507/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_assign_composite_foreign_key_belongs_to_association() {
    use loco_orm_conformance::fixtures::{sharded_blogs, sharded_comments};
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    // `comment = sharded_comments(:great_comment_blog_post_one)`, `another_blog = sharded_blogs(:sharded_blog_two)`
    let comment = CkComment::find(Id::new(sharded_comments::GREAT_COMMENT_BLOG_POST_ONE))
        .on(&tx)
        .await
        .unwrap();
    let another = sharded_blogs::SHARDED_BLOG_TWO;
    check_held(
        "L375",
        &["refute_equal"],
        comment.blog_id.map(i64::from) != Some(another),
    );
    // `blog_post = BlogPost.new(title: "New post", blog_id: another_blog.id)`, `comment.blog_post = blog_post`:
    // the comment's `blog_id` is the parent's, before anything is saved.
    let held = Graph::of(&comment).belongs_to(
        CkComment::blog_post,
        CkBlogPost::new()
            .set(CkBlogPost::blog_id, i32::try_from(another).unwrap())
            .set(CkBlogPost::title, "New post"),
    );
    // The record the comment holds is the new one, with the two values it was given.
    let targets = held.targets(CkComment::blog_post);
    check_held(
        "L380",
        &["assert_equal"],
        targets.len() == 1
            && targets[0].new_record()
            && targets[0].get(CkBlogPost::title).as_deref() == Some("New post")
            && targets[0].get(CkBlogPost::blog_id).map(i64::from) == Some(another),
    );
    let link = held.assigned_link(CkComment::blog_post);
    let blog_id = link
        .iter()
        .find(|(column, _)| *column == "blog_id")
        .and_then(|(_, bind)| bind.clone())
        .and_then(|bind| <i32 as loco_orm::types::SqlType>::from_bind(&bind))
        .map(i64::from);
    check("L381", &blog_id);
    check("L382", &blog_id);
}
