//! Unit RR (D219): the readonly rows of the association files (`inner_join_association_test.rb`,
//! `belongs_to_associations_test.rb`, `has_one_associations_test.rb`,
//! `has_and_belongs_to_many_associations_test.rb`, `eager_test.rb`) and the `touch_later` row of
//! `has_one_associations_test.rb`.
//!
//! A test's id is its function name, so the rows of several Rails files live in this module.
use crate::common::gap;
use loco_orm_conformance::ar::assoc::h1::Project;
use loco_orm_conformance::ar::eg::EgFirm;
use loco_orm_conformance::ar::ht::{HtPost, HtTag};
use loco_orm_conformance::ar::ij::{Author, Post};
use loco_orm_conformance::ar::rr::ReadonlyP;
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :essays, :posts, :comments, :categories,
/// :categories_posts, :categorizations, :taggings, :tags, :people, :sharded_comments,
/// :sharded_blog_posts` (`inner_join_association_test.rb:17`).
const INNER_JOIN: &[&str] = &[
    "authors",
    "author_addresses",
    "essays",
    "posts",
    "comments",
    "categories",
    "categories_posts",
    "categorizations",
    "taggings",
    "tags",
    "people",
    "sharded_comments",
    "sharded_blog_posts",
];

#[tokio::test]
async fn associations__inner_join_association__test_find_with_implicit_inner_joins_without_select_does_not_imply_readonly(
) {
    let cx = Cx::new(INNER_JOIN).await;
    let tx = cx.tx().await;
    // `Author.joins(:posts)`
    let authors = Author::query()
        .join(Author::posts)
        .order_by(Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L137", &authors.is_empty());
    check("L138", &!authors.iter().any(ReadonlyP::readonly_p));
}

#[tokio::test]
async fn associations__inner_join_association__test_find_with_implicit_inner_joins_honors_readonly_with_select(
) {
    let cx = Cx::new(INNER_JOIN).await;
    let tx = cx.tx().await;
    // `Author.joins(:posts).select("authors.*").to_a`: `authors.*` is every column of the author,
    // which is what a model query selects.
    let authors = Author::query()
        .join(Author::posts)
        .order_by(Author::id)
        .all(&tx)
        .await
        .unwrap();
    check("L143", &authors.is_empty());
    check("L144", &authors.iter().all(|author| !author.readonly_p()));
}

#[tokio::test]
async fn associations__inner_join_association__test_find_with_implicit_inner_joins_honors_readonly_false(
) {
    let cx = Cx::new(INNER_JOIN).await;
    let tx = cx.tx().await;
    // `Author.joins(:posts).readonly(false).to_a`
    let authors = Author::query()
        .join(Author::posts)
        .order_by(Author::id)
        .readonly()
        .writable()
        .all(&tx)
        .await
        .unwrap();
    check("L149", &authors.is_empty());
    check("L150", &authors.iter().all(|author| !author.readonly_p()));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_cant_save_readonly_association() {
    if gap("readonly-association") {
        return;
    }
    unreachable!("known gap: readonly-association");
}

#[tokio::test]
async fn associations__has_one_associations__test_cant_save_readonly_association() {
    if gap("readonly-association") {
        return;
    }
    unreachable!("known gap: readonly-association");
}

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_dynamic_find_all_should_respect_readonly_access(
) {
    if gap("readonly-association") {
        return;
    }
    unreachable!("known gap: readonly-association");
}

#[tokio::test]
async fn associations__eager__test_loading_associations_dont_leak_instance_state() {
    if gap("readonly-association") {
        return;
    }
    unreachable!("known gap: readonly-association");
}

#[tokio::test]
async fn associations__eager__test_preloading_readonly_association() {
    if gap("readonly-association") {
        return;
    }
    unreachable!("known gap: readonly-association");
}

#[tokio::test]
async fn associations__eager__test_eager_loading_readonly_association() {
    if gap("readonly-association") {
        return;
    }
    unreachable!("known gap: readonly-association");
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_create() {
    if gap("touch-later-has-one") {
        return;
    }
    unreachable!("known gap: touch-later-has-one");
}

const HABTM: &[&str] = &[
    "accounts",
    "companies",
    "categories",
    "posts",
    "categories_posts",
    "developers",
    "projects",
    "developers_projects",
    "parrots",
    "pirates",
    "parrots_pirates",
    "treasures",
    "price_estimates",
    "tags",
    "taggings",
    "computers",
];

#[tokio::test]
async fn associations__has_and_belongs_to_many_associations__test_scoped_find_on_through_association_doesnt_return_read_only_records(
) {
    let cx = Cx::new(HABTM).await;
    let tx = cx.tx().await;
    // `tag = Post.find(1).tags.find_by_name("General")`: a row of a through association is a plain
    // row, so it can be saved.
    let post = HtPost::find(Id::new(1), &tx).await.unwrap();
    let tag = post
        .related(HtPost::tags)
        .find_by(HtTag::name.eq("General"), &tx)
        .await
        .unwrap()
        .unwrap();
    let saved = tag.change().update(&tx).await;
    check("L788", &saved.is_ok());
}

const EAGER: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "categories",
    "companies",
    "accounts",
    "tags",
    "taggings",
    "people",
    "readers",
    "categorizations",
    "owners",
    "pets",
    "jobs",
    "references",
    "developers",
    "projects",
    "developers_projects",
    "members",
    "memberships",
    "clubs",
    "subscribers",
    "subscriptions",
    "books",
];

#[tokio::test]
async fn associations__eager__test_eager_loading_non_readonly_association() {
    let cx = Cx::new(EAGER).await;
    let tx = cx.tx().await;
    // has_one: `Firm.where(id: "1").eager_load(:account).first!`
    let firm = EgFirm::query()
        .filter(EgFirm::id.eq(Id::new(1)))
        .with(EgFirm::account)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1580",
        &firm.account().is_some_and(|account| !account.readonly_p()),
    );
    // has_and_belongs_to_many: `Project.where(id: "2").eager_load(:developers).first!`
    let project = Project::query()
        .filter(Project::id.eq(Id::new(2)))
        .with(Project::developers)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1584",
        &project
            .developers()
            .first()
            .is_some_and(|developer| !developer.readonly_p()),
    );
    // has_many :through: `Author.where(id: "1").eager_load(:comments).first!`
    let david = Author::query()
        .filter(Author::id.eq(Id::new(1)))
        .with(Author::comments)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1588",
        &david
            .comments()
            .first()
            .is_some_and(|comment| !comment.readonly_p()),
    );
    // belongs_to: `Post.where(id: "1").eager_load(:author).first!`
    let post = Post::query()
        .filter(Post::id.eq(Id::new(1)))
        .with(Post::author)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1592",
        &post.author().is_some_and(|author| !author.readonly_p()),
    );
}
