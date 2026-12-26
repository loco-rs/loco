//! Unit EP (D248): eager loading and preload statement shape.
#![allow(non_snake_case)]

use crate::common::relation;
use loco_orm_conformance::ar::assoc::k1::Author as K1Author;
use loco_orm_conformance::ar::assoc::t4::{Category, Essay};
use loco_orm_conformance::ar::ep::{
    EpAuthor, EpClub, EpComment, EpMembership, EpPost, EpPostesque,
};
use loco_orm_conformance::ar::na::Author as NaAuthor;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["authors", "author_addresses", "posts", "comments"];

const THROUGH: &[&str] = &["authors", "posts", "comments", "categories", "essays"];

#[tokio::test]
async fn associations__eager__test_duplicate_middle_objects() {
    let cx = Cx::new(&["authors", "posts", "comments"]).await;
    let tx = cx.tx().await;
    // `includes: [post: :author]` with `where: "post_id = 1"`: the comments share one post.
    let comments = EpComment::query()
        .filter(EpComment::post_id.eq(Id::<EpPost>::new(1)))
        .includes(EpComment::post.includes(EpPost::author))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        Ok::<_, Error>(
            comments
                .iter()
                .map(|c| c.post().author().map(|a| a.name.clone()))
                .collect::<Vec<_>>(),
        )
    })
    .await;
    check("L264", &sql.statements.len());
    check("L264/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_including_duplicate_objects_from_has_many() {
    use loco_orm_conformance::ar::ep::EpCategory as HbCategory;
    use loco_orm_conformance::ar::ep::EpComment as HbComment;
    use loco_orm_conformance::ar::ep::EpPost as HbPost;
    let cx = Cx::new(&[
        "authors",
        "posts",
        "comments",
        "categories",
        "categories_posts",
    ])
    .await;
    let tx = cx.tx().await;
    let car_post = HbPost::new()
        .set(EpPost::title, "foo")
        .set(EpPost::body, "I like cars!")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let general = HbCategory::query()
        .filter(HbCategory::name.eq("General"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let technology = HbCategory::query()
        .filter(HbCategory::name.eq("Technology"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    general
        .assoc(HbCategory::posts)
        .push(&car_post)
        .on(&tx)
        .await
        .unwrap();
    technology
        .assoc(HbCategory::posts)
        .push(&car_post)
        .on(&tx)
        .await
        .unwrap();
    HbComment::new()
        .set(EpComment::post_id, car_post.id)
        .set(EpComment::body, "hmm")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `includes: { posts: :comments }` where `posts.id`: the join keeps the one post, whose
    // comments are the new one, for each of the two categories.
    let categories = HbCategory::query()
        .eager_load(HbCategory::posts.eager_load(HbPost::comments))
        .filter(HbPost::id.eq(car_post.id))
        .order(HbCategory::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let rows: Vec<loco_orm::Result<Vec<HbComment>>> = categories
        .iter()
        .map(|c| Ok(c.posts()[0].comments().to_vec()))
        .collect();
    check("L291", &relation("Comment", &rows[0]));
    check("L291#1", &relation("Comment", &rows[1]));
}

#[tokio::test]
async fn associations__eager__test_order_on_join_table_with_include_and_limit() {
    use loco_orm_conformance::ar::assoc::{Developer, DevelopersProject};
    let cx = Cx::new(&["developers", "projects", "developers_projects"]).await;
    let tx = cx.tx().await;
    // `includes: "projects", order: "developers_projects.joined_on DESC", limit: 5`
    let developers = Developer::query()
        .eager_load(Developer::developers_projects.eager_load(DevelopersProject::project))
        .order(DevelopersProject::joined_on.desc())
        .limit(5)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1180", &developers.len());
}

#[tokio::test]
async fn associations__eager__test_preloading_of_instance_dependent_associations_is_supported() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.preload(:posts_with_signature)`: the scope reads each owner, one statement each.
    let authors = EpAuthor::query()
        .includes(EpAuthor::posts_with_signature)
        .order(EpAuthor::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1507", &authors.is_empty());
    // `assert_predicate author.posts_with_signature, :loaded?`: the accessor exists only when preloaded.
    for author in &authors {
        check("L1509", &author.posts_with_signature().iter().all(|_| true));
    }
}

#[tokio::test]
async fn associations__eager__test_eager_loading_of_instance_dependent_associations_is_not_supported(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = EpAuthor::query()
        .eager_load(EpAuthor::posts_with_signature)
        .all()
        .on(&tx)
        .await;
    check_err("L1515", &result);
    let message = result.unwrap_err().to_string();
    check_match(
        "L1518",
        &message,
        "association scope 'posts_with_signature' is",
    );
}

#[tokio::test]
async fn associations__eager__test_preloading_of_optional_instance_dependent_associations_is_supported(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = EpAuthor::query()
        .includes(EpAuthor::posts_mentioning_author)
        .order(EpAuthor::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1523", &authors.is_empty());
    for author in &authors {
        check(
            "L1525",
            &author.posts_mentioning_author().iter().all(|_| true),
        );
    }
}

#[tokio::test]
async fn associations__eager__test_eager_loading_of_optional_instance_dependent_associations_is_not_supported(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = EpAuthor::query()
        .eager_load(EpAuthor::posts_mentioning_author)
        .all()
        .on(&tx)
        .await;
    check_err("L1531", &result);
    let message = result.unwrap_err().to_string();
    check_match(
        "L1534",
        &message,
        "association scope 'posts_mentioning_author' is",
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preload_multiple_instances_of_the_same_record(
) {
    let cx = Cx::new(&["clubs", "memberships"]).await;
    let tx = cx.tx().await;
    let club = EpClub::new()
        .set(EpClub::name, "Aaron cool banana club")
        .create()
        .on(&tx)
        .await
        .unwrap();
    EpMembership::new()
        .set(EpMembership::club_id, club.id)
        .set(EpMembership::member_id, 9001)
        .create()
        .on(&tx)
        .await
        .unwrap();
    EpMembership::new()
        .set(EpMembership::club_id, club.id)
        .set(EpMembership::member_id, 9002)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Club.joins(:memberships).preload(:membership)`: the join repeats the club once per
    // membership, and every repeat carries the membership.
    let preloaded = EpClub::query()
        .joins(EpClub::memberships)
        .includes(EpClub::membership)
        .filter(EpClub::id.eq(club.id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        Ok::<_, Error>(
            preloaded
                .iter()
                .map(|c| {
                    c.membership()
                        .expect("every repeat of the club carries its membership")
                        .id
                })
                .collect::<Vec<_>>(),
        )
    })
    .await;
    check("L126", &sql.statements.len());
    check("L126/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_of_through_records() {
    let cx = Cx::new(THROUGH).await;
    let tx = cx.tx().await;
    let david = K1Author::find(1).on(&tx).await.unwrap();
    // `[:hello_post_comments, :comments]`: the two posts statements differ by scope, the comments
    // statement is one for both.
    let (_, sql) = capture(async {
        Preloader::on(vec![david])
            .includes(K1Author::hello_post_comments)
            .includes(K1Author::comments)
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L925", &sql.statements.len());
    check("L925/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_does_not_group_same_scope_different_key_name() {
    let cx = Cx::new(&["authors", "posts"]).await;
    let tx = cx.tx().await;
    let post = EpPost::find(1).on(&tx).await.unwrap();
    let last = EpAuthor::query()
        .order(EpAuthor::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let postesque = EpPostesque::new()
        .set(EpPostesque::author_name, last.name.clone())
        .create()
        .on(&tx)
        .await
        .unwrap();
    // Same target, same scope, but the post reaches authors by `id` and the postesque by `name`.
    let (_, sql) = capture(async {
        Preloader::on(vec![post])
            .includes(EpPost::author)
            .also(Preloader::on(vec![postesque]).includes(EpPostesque::author))
            .run()
            .on(&tx)
            .await
    })
    .await;
    check("L1252", &sql.statements.len());
    check("L1252/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_with_available_records_with_through_association() {
    let cx = Cx::new(THROUGH).await;
    let tx = cx.tx().await;
    let david = NaAuthor::find(1).on(&tx).await.unwrap();
    let categories = Category::query()
        .order(Category::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // One statement reads the middle records (essays); the categories come from the pool.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![david])
            .includes(NaAuthor::essay_category.available(categories.clone()))
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1356", &sql.statements.len());
    check("L1356/1:assert_equal", &sql.statements.len());
    let (held, reads) = capture(async { loaded[0].essay_category().cloned() }).await;
    check("L1361", &(held.is_some() && reads.statements.is_empty()));
    check("L1362", &held.map(|c| categories.contains(&c)));
}

#[tokio::test]
async fn associations__test_preload_with_only_some_records_available_with_through_associations() {
    let cx = Cx::new(THROUGH).await;
    let tx = cx.tx().await;
    let mary = NaAuthor::find(2).on(&tx).await.unwrap();
    let dave = NaAuthor::find(1).on(&tx).await.unwrap();
    let technology = Category::query()
        .filter(Category::name.eq("Technology"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let mary_essay = Essay::query()
        .filter(Essay::writer_id.eq("Mary"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    mary_essay
        .change()
        .set(Essay::category_id, Some(technology.name.clone()))
        .update()
        .on(&tx)
        .await
        .unwrap();
    // The pool holds only mary's category: one statement for the essays, one for dave's category.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![mary, dave])
            .includes(NaAuthor::essay_category.available([technology.clone()]))
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1374", &sql.statements.len());
    check("L1374/1:assert_equal", &sql.statements.len());
    let ((of_mary, of_dave), reads) = capture(async {
        (
            loaded[0].essay_category().cloned(),
            loaded[1].essay_category().cloned(),
        )
    })
    .await;
    check("L1378", &reads.statements.len());
    check("L1378/0:assert_same", &of_mary);
    check("L1378/2:assert_equal", &of_dave);
}
