//! `associations/has_many_through_associations_test.rb`: the rows of unit T4 (D179).
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::{t3, t4};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :readers, :people, :comments, :authors, :categories, :taggings, :tags,
/// :owners, :pets, :toys, :jobs, :references, :companies, :members, :author_addresses,
/// :subscribers, :books, :subscriptions, :developers, :categorizations, :essays, ..`
const FIXTURES: &[&str] = &[
    "posts", "readers", "people", "comments", "authors", "categories", "taggings", "tags", "owners",
    "pets", "toys", "jobs", "references", "companies", "members", "author_addresses", "subscribers",
    "books", "subscriptions", "developers", "categorizations", "essays", "categories_posts",
    "clubs", "memberships", "organizations", "author_favorites",
];

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_create_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1, &tx).await.unwrap();
    let bob = awdr
        .assoc(t4::Book::subscribers)
        .create(t4::Subscriber::new().nick("bob"), &tx)
        .await
        .unwrap();
    // The returned row is the insert; the join row's counter cache moved `books_count` on the
    // stored row, which Rails mirrors in memory.
    let stored = t4::Subscriber::find(bob.nick.clone(), &tx).await.unwrap();
    check("L65", &stored);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_existing_with_nonstandard_primary_key_on_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2, &tx).await.unwrap();
    let general = t4::Category::query().filter(t4::Category::name.eq("General")).first(&tx).await.unwrap().unwrap();
    t4::Categorization::new()
        .author_id(mary.id)
        .named_category_name(general.name.clone())
        .create(&tx)
        .await
        .unwrap();
    let first = mary.related(t4::Author::named_categories).first(&tx).await.unwrap();
    check("L991", &first);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_create_with_nonstandard_primary_key_on_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2, &tx).await.unwrap();
    let category = mary
        .assoc(t4::Author::named_categories)
        .create(t4::Category::new().name("Primary"), &tx)
        .await
        .unwrap();
    let joined = t4::Categorization::query()
        .filter(t4::Categorization::author_id.eq(mary.id))
        .filter(t4::Categorization::named_category_name.eq(category.name.clone()))
        .exists(&tx)
        .await
        .unwrap();
    check("L1005", &joined);
    let all = mary.related(t4::Author::named_categories).order_by(t4::Category::id).all(&tx).await;
    check("L1006", &relation("Category", &all));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_delete_with_nonstandard_primary_key_on_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = t4::Author::find(2, &tx).await.unwrap();
    let category = mary
        .assoc(t4::Author::named_categories)
        .create(t4::Category::new().name("Primary"), &tx)
        .await
        .unwrap();
    mary.assoc(t4::Author::named_categories).delete(&category, &tx).await.unwrap();
    let joined = t4::Categorization::query()
        .filter(t4::Categorization::author_id.eq(mary.id))
        .filter(t4::Categorization::named_category_name.eq(category.name.clone()))
        .exists(&tx)
        .await
        .unwrap();
    check("L1020", &joined);
    let left = mary.related(t4::Author::named_categories).all(&tx).await;
    check("L1021", &relation("Category", &left));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_setter_with_string_primary_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = t4::Book::find(1, &tx).await.unwrap();
    let second = t4::Subscriber::find("webster132".to_owned(), &tx).await.unwrap();
    awdr.assoc(t4::Book::subscribers).set_ids(["webster132".to_owned()], &tx).await.unwrap();
    let after_set = awdr.related(t4::Book::subscribers).all(&tx).await.unwrap();
    awdr.assoc(t4::Book::subscribers).set_ids(Vec::<String>::new(), &tx).await.unwrap();
    let after_clear = awdr.related(t4::Book::subscribers).all(&tx).await.unwrap();
    check("L1047", &(after_set == vec![second] && after_clear.is_empty()));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_has_one_reflection() {
    // `has_many :very_special_comments, through: :posts` over a `has_one` source.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = t3::Author::find(1, &tx).await.unwrap();
    let comments = david.related(t3::Author::very_special_comments).all(&tx).await;
    check("L971", &relation("VerySpecialComment", &comments));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_with_through_having_conditions() {
    // `impatient_people` is through `skimmers` (`where skimmer: true`): the join row carries it.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let thinking = t4::Post::find(2, &tx).await.unwrap();
    let before = thinking.related(t4::Post::impatient_people).count(&tx).await.unwrap();
    thinking
        .assoc(t4::Post::impatient_people)
        .create(t4::ReaderPerson::new().first_name("foo"), &tx)
        .await
        .unwrap();
    let after = thinking.related(t4::Post::impatient_people).count(&tx).await.unwrap();
    check("L753", &(before + 1 == after).then_some(after));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_and_invalid_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    let before = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    let invalid = firm.assoc(t4::Company::developers).create(t4::Developer::new().name("0"), &tx).await;
    let after = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    invalid.unwrap_err();
    check("L774", &(after as i64 - before as i64));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_bang_and_invalid_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    let before = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    let invalid = firm.assoc(t4::Company::developers).create(t4::Developer::new().name("0"), &tx).await;
    let after = firm.related(t4::Company::developers).count(&tx).await.unwrap();
    invalid.unwrap_err();
    check("L784", &(after as i64 - before as i64));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_push_with_invalid_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    let pushed = firm.assoc(t4::Company::developers).create(t4::Developer::new().name("0"), &tx).await;
    check_err("L794", &pushed);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_push_with_invalid_join_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = t4::Company::find(1, &tx).await.unwrap();
    // A new developer, then a stored one: both fail on the join row.
    let created = firm.assoc(t4::Company::strict_developers).create(t4::Developer::new().name("lifo"), &tx).await;
    check_err("L803", &created);
    let lifo = t4::Developer::new().name("lifo").create(&tx).await.unwrap();
    let pushed = firm.assoc(t4::Company::strict_developers).push(&lifo, &tx).await;
    check_err("L808", &pushed);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_through_belongs_to_with_dependent_destroy() {
    // `Reference.before_destroy` writes `person.update comments: "Reference destroyed"`: a hook
    // gets a bare `Executor` (`Callbacks::after_write<E: Executor>`), which cannot run a typed
    // write (`Primary` + `InTransaction`).
    if gap("callback-chain") {
        return;
    }
}
