//! Unit XC (sprint): association rows with raw SQL text or an aliased self-join.

use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::k1 as k;
use loco_orm_conformance::ar::assoc::xc::XcPost;
use loco_orm_conformance::ar::ij::Person;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "posts",
    "authors",
    "author_addresses",
    "categories",
    "categorizations",
    "comments",
    "tags",
    "taggings",
    "ratings",
    "author_favorites",
    "vertices",
    "items",
    "books",
    "edges",
];

/// `authors(:david).comments.merge(where: "comments.type='SpecialComment'", order: "comments.id").first`.
#[tokio::test]
async fn associations__join_model__test_has_many_through_has_many_find_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1).on(&tx).await.unwrap();
    let comment = david
        .related(k::Author::comments)
        .filter(raw::condition("comments.\"type\"='SpecialComment'"))
        .order(raw_expr::<i64>("comments.id"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L406", &comment);
}

/// `Post.joins(:very_special_comment_with_string_joins).first`: the scope's string join follows the link.
#[tokio::test]
async fn associations__join_model__test_eager_association_with_scope_with_string_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = XcPost::query()
        .joins(XcPost::very_special_comment_with_string_joins)
        .order(XcPost::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L776", &post);
}

/// `Person.eager_load(primary_contact: :primary_contact).where("primary_contacts_people_2.first_name = ?", "Susan")
/// .order("people.id").first`: the stashed association is grafted on the right parent.
#[tokio::test]
async fn associations__cascaded_eager_loading__test_eager_association_loading_grafts_stashed_associations_to_correct_parent(
) {
    let cx = Cx::new(&["people"]).await;
    let tx = cx.tx().await;
    let person = Person::query()
        .eager_load(Person::primary_contact.eager_load(Person::primary_contact))
        .filter(raw::condition("primary_contacts_people_2.first_name = ?").bind("Susan".to_owned()))
        .order(raw_expr::<i64>("people.id"))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L45", &person.as_deref());
}

/// `Author.joins({ comments_for_first_author: :post }, "inner join posts posts_alias on ..").eager_load(:categories).take`:
/// a scoped through link, a string join and an eager load in one statement.
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_scope_should_accept_string_and_hash_join(
) {
    use loco_orm_conformance::ar::assoc::xc::XcAuthor;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = XcAuthor::query()
        .joins(XcAuthor::comments_for_first_author)
        .joins_sql("inner join posts posts_alias on authors.id = posts_alias.author_id")
        .eager_load(XcAuthor::categories)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1518", &author.as_deref());
}
