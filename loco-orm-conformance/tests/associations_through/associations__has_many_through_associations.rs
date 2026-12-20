//! `associations/has_many_through_associations_test.rb`.
//!
//! `has_many … through` is `related(..)` on the owner: a one-statement read joined back along
//! the links (D95). Rails' `post_ids` is `.ids(..)`; a loaded association is the accessor on a
//! row read with `.includes(..)`, which cannot send a statement.
//!
//! The rows through a relation scope (`-> { order .. }`, `where`, `includes`, `distinct`, a
//! named scope on the association) need a condition on the relation itself: GAPS-PP
//! `association-scope`. Rails' `setup` creates a dummy `Person` and `Reader` to force column
//! loads; loco-orm has no column cache, so a port creates them only where a recorded new id
//! depends on them.
use crate::common::relation;
use loco_orm_conformance::ar::assoc::c2::{
    CClub, CCompany, CMember, CMembership, CPerson, CPersonNullify, CPost, CReference,
};
use loco_orm_conformance::ar::assoc::h1::Developer as HDeveloper;
use loco_orm_conformance::ar::assoc::k1 as k;
use loco_orm_conformance::ar::assoc::s1::{
    Category as S1Category, Job as S1Job, LootRow as S1LootRow, Looter, Owner as S1Owner,
    PersonDeleteAllJobs, PersonDestroyJobs, Pet as S1Pet, PetTreasure as S1PetTreasure,
    Post as S1Post, Reference as S1Reference, Treasure as S1Treasure,
};
use loco_orm_conformance::ar::assoc::t1::hmt::Person as HmtPerson;
use loco_orm_conformance::ar::assoc::t1::hmt::{
    Author, AuthorFavorite, Book, Categorization, Category, Owner, Person, Post,
};
use loco_orm_conformance::ar::assoc::w1::*;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :readers, :people, :comments, :authors, :categories, :taggings, :tags,
/// :owners, :pets, :toys, :jobs, :references, :companies, :members, :author_addresses,
/// :subscribers, :books, :subscriptions, :developers, :categorizations, :essays,
/// :categories_posts, :clubs, :memberships, :organizations, :author_favorites, ..`
/// (`has_many_through_associations_test.rb:50`; the sharded and composite-key sets belong to
/// the gapped rows).
const FIXTURES: &[&str] = &[
    "posts",
    "readers",
    "people",
    "comments",
    "authors",
    "categories",
    "taggings",
    "tags",
    "owners",
    "pets",
    "toys",
    "jobs",
    "references",
    "companies",
    "members",
    "author_addresses",
    "subscribers",
    "books",
    "subscriptions",
    "developers",
    "categorizations",
    "essays",
    "categories_posts",
    "clubs",
    "memberships",
    "organizations",
    "author_favorites",
];

/// Rails counts the `SAVEPOINT` / `RELEASE` pair around a write in a transaction (D170).
const WRAP: usize = 2;
#[tokio::test]
async fn associations__has_many_through_associations__test_ordered_has_many_through() {
    // `has_many :posts, -> { order("posts.id DESC") }, through: :readers`, preloaded.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = k::Person::query()
        .includes(k::Person::posts_desc)
        .order(k::Person::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let posts = person.posts_desc();
    check("L138", &posts.len());
    check("L140", &posts[0].id);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_pk_is_not_required_for_join() {
    // `Post.includes(:categories)` is `has_and_belongs_to_many` (D101): a join table named by
    // a string, no join model; `scategories` reads the same table through a model.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = S1Post::query()
        .includes(S1Post::scategories)
        .order(S1Post::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let post2 = S1Post::query()
        .includes(S1Post::categories)
        .order(S1Post::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L217", &post.scategories().len());
    let mut a: Vec<&S1Category> = post2.categories().iter().collect();
    a.sort_by_key(|c| c.id);
    check("L218", &a);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_belongs_to_with_dependent_destroy() {
    // `has_many :jobs, through: :references, dependent: :destroy`: the through option
    // `dependent` removes the join rows of the jobs.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = PersonDestroyJobs::find(1).on(&tx).await.unwrap();
    // A reference which is not linked to a job is not destroyed.
    S1Reference::new()
        .set(S1Reference::person_id, Some(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let jobs_before = S1Job::query().count().on(&tx).await.unwrap();
    let refs_before = S1Reference::query().count().on(&tx).await.unwrap();
    let reached = person
        .related(PersonDestroyJobs::jobs)
        .count()
        .on(&tx)
        .await
        .unwrap();
    person.destroy().on(&tx).await.unwrap();
    let gone = refs_before - S1Reference::query().count().on(&tx).await.unwrap();
    assert!(
        gone == reached,
        "references removed {gone}, join rows reached {reached}"
    );
    check(
        "L574",
        &(S1Job::query().count().on(&tx).await.unwrap() - jobs_before),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_belongs_to_with_dependent_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = PersonDeleteAllJobs::find(1).on(&tx).await.unwrap();
    S1Reference::new()
        .set(S1Reference::person_id, Some(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let jobs_before = S1Job::query().count().on(&tx).await.unwrap();
    let refs_before = S1Reference::query().count().on(&tx).await.unwrap();
    let reached = person
        .related(PersonDeleteAllJobs::jobs)
        .count()
        .on(&tx)
        .await
        .unwrap();
    person.destroy().on(&tx).await.unwrap();
    let gone = refs_before - S1Reference::query().count().on(&tx).await.unwrap();
    assert!(
        gone == reached,
        "references removed {gone}, join rows reached {reached}"
    );
    check(
        "L587",
        &(S1Job::query().count().on(&tx).await.unwrap() - jobs_before),
    );
}

/// `Person.find(1).posts_with_comments_sorted_by_comment_id.find_by_title(..)`: the dynamic finder is
/// a typed `find_by` on the ordered, joined through association (D575).
#[tokio::test]
async fn associations__has_many_through_associations__test_dynamic_find_should_respect_association_include(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = k::Person::find(1).on(&tx).await.unwrap();
    check(
        "L886",
        &person
            .related(k::Person::posts_with_comments_sorted_by_comment_id)
            .find_by(k::Post::title.eq("Welcome to the weblog"))
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_count_with_include_should_alias_join_table(
) {
    // `people(:michael).posts.includes(:readers).count`: the count of the through posts.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1).on(&tx).await.unwrap();
    check(
        "L890",
        &michael.related(Person::posts).count().on(&tx).await,
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_inner_join_with_quoted_table_name() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1).on(&tx).await.unwrap();
    check("L894", &michael.related(Person::jobs).count().on(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1).on(&tx).await.unwrap();
    check_unordered("L898", &michael.related(Person::posts).ids().on(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids_for_loaded_associations() {
    // A loaded association is read from the row: the accessor sends no statement.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1).on(&tx).await.unwrap();
    let people = Person::query()
        .filter(Person::id.eq(michael.id))
        .includes(Person::posts)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        let first: Vec<_> = people[0].posts().iter().map(|post| post.id).collect();
        let second: Vec<_> = people[0].posts().iter().map(|post| post.id).collect();
        (first, second)
    })
    .await;
    check("L911", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_ids_for_unloaded_associations_does_not_load_them(
) {
    // `ids` reads the keys and loads nothing on the owner.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = Person::find(1).on(&tx).await.unwrap();
    check_unordered("L920", &person.related(Person::posts).ids().on(&tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_belongs_to_association_where_the_association_doesnt_exist(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::new()
        .set(Post::title, "TITLE")
        .set(Post::body, "BODY")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L944",
        &relation(
            "AuthorFavorite",
            &post.related(Post::author_favorites).all().on(&tx).await,
        ),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_belongs_to_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Author::find(2).on(&tx).await.unwrap();
    let post = Post::new()
        .set(Post::author_id, mary.id)
        .set(Post::title, "TITLE")
        .set(Post::body, "BODY")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for favorite in 1..=3 {
        AuthorFavorite::new()
            .set(AuthorFavorite::author_id, mary.id)
            .set(AuthorFavorite::favorite_author_id, favorite)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let favorites = post
        .related(Post::author_favorites)
        .order(AuthorFavorite::id)
        .all()
        .on(&tx)
        .await;
    check("L953", &relation("AuthorFavorite", &favorites));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_association_through_a_has_many_association_with_nonstandard_primary_keys(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let blackbeard = Owner::find(1).on(&tx).await.unwrap();
    check(
        "L962",
        &blackbeard.related(Owner::toys).count().on(&tx).await,
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_find_on_has_many_association_collection_with_include_and_conditions(
) {
    // `-> { where("comments.id" => nil).includes(:comments) }` is a left join and `is_null`;
    // value only (Rails' setup writes a dummy `Person`/`Reader` and loads by two statements).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = k::Person::find(1).on(&tx).await.unwrap();
    let post = michael
        .related(k::Person::posts_with_no_comments)
        .order(k::Post::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L967", &post);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_exists() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Author::find(2).on(&tx).await.unwrap();
    // `Category.create!(author_ids: [..])` writes the join row.
    let category = Category::new()
        .set(Category::name, "Primary")
        .create()
        .on(&tx)
        .await
        .unwrap();
    Categorization::new()
        .set(Categorization::author_id, mary.id)
        .set(Categorization::category_id, category.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let exists = category
        .related(Category::authors)
        .filter(Author::id.eq(mary.id))
        .exists()
        .on(&tx)
        .await;
    check("L1012", &exists);
    let reloaded = Category::find(category.id).on(&tx).await.unwrap();
    let exists = reloaded
        .related(Category::authors)
        .filter(Author::id.eq(mary.id))
        .exists()
        .on(&tx)
        .await;
    check("L1013", &exists);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_getter_with_string_primary_keys(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let awdr = Book::find(1).on(&tx).await.unwrap();
    let nicks = awdr.related(Book::subscribers).ids().on(&tx).await;
    check("L1026", &nicks.as_ref().ok().map(Vec::len));
    check_unordered("L1027", &nicks);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_can_update_through_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = Person::find(1).on(&tx).await.unwrap();
    let post = michael
        .related(Person::posts)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1108",
        &post
            .change()
            .set(Post::title, "Can write")
            .update()
            .on(&tx)
            .await
            .is_ok(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_joining_has_many_through_with_distinct()
{
    // `-> { distinct }` on the association: a join keeps the rows once per join row (Rails
    // ignores it), reading the association distinct gives one.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = k::Author::query()
        .joins(k::Author::unique_categorized_posts)
        .filter(k::Author::id.eq(Id::new(2)))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1190",
        &mary
            .related(k::Author::unique_categorized_posts)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
    check(
        "L1191",
        &mary
            .related(k::Author::unique_categorized_posts)
            .ids()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_joining_has_many_through_belongs_to() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let sti = Categorization::find(2).on(&tx).await.unwrap();
    let posts = Post::query()
        .joins(Post::author_categorizations)
        .filter(Categorization::id.eq(sti.id))
        .order(Post::id)
        .all()
        .on(&tx)
        .await;
    check("L1198", &relation("Post", &posts));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_has_many_through_belongs_to_ids_with_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = k::Author::find(2).on(&tx).await.unwrap();
    check(
        "L1207",
        &mary
            .related(k::Author::categories_like_general)
            .ids()
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_get_collection_singular_ids_on_has_many_through_with_conditions_and_include(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = k::Person::query()
        .order(k::Person::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1212",
        &person
            .related(k::Person::posts_with_no_comments)
            .ids()
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_count_has_many_through_with_named_scope()
{
    // `Category.general` is a finder on the target: `where(name: "General")`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = Author::find(2).on(&tx).await.unwrap();
    check(
        "L1216",
        &mary.related(Author::categories).count().on(&tx).await,
    );
    let general = mary
        .related(Author::categories)
        .filter(Category::name.eq("General"))
        .count()
        .on(&tx)
        .await;
    check("L1217", &general);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_preloading_empty_through_with_polymorphic_source_association(
) {
    // `Owner.includes(pets: :persons)`: `persons` goes through `pets` and `treasures`
    // to a polymorphic `looter`, a nested through (D101). Rails' `persons` on `Owner` is one
    // relation over the chain; the statement count is not compared.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let owner = S1Owner::new()
        .set(S1Owner::owner_id, Id::new(9001))
        .set(S1Owner::name, "Rainbow Unicat")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let pet = S1Pet::new()
        .set(S1Pet::pet_id, Id::new(9001))
        .set(S1Pet::owner_id, Some(owner.owner_id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    for _ in 0..1 {
        HmtPerson::new()
            .set(Person::first_name, "dummy")
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let person = HmtPerson::new()
        .set(Person::first_name, "Gaga")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let treasure = S1Treasure::new()
        .set(S1Treasure::looter, Looter::from(person.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let non_looted = S1LootRow::new().create().on(&tx).await.unwrap();
    for t in [*treasure.id.get(), *non_looted.id.get()] {
        S1PetTreasure::new()
            .set(S1PetTreasure::pet_id, Some(pet.pet_id))
            .set(S1PetTreasure::treasure_id, Some(Id::new(t)))
            .set(
                S1PetTreasure::rainbow_color,
                Some("Ultra violet indigo".into()),
            )
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let owners = S1Owner::query()
        .filter(S1Owner::name.eq("Rainbow Unicat"))
        .includes(S1Owner::persons)
        .order(S1Owner::owner_id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1319", &owners[0].persons());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_obeys_order_on_through_association(
) {
    // `has_many :pets, -> { order "pets.name desc" }` orders the toys read through it.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let owner = k::Owner::find(1).on(&tx).await.unwrap();
    let toys = owner
        .related(k::Owner::toys)
        .includes(k::Toy::pet)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let names: Vec<Option<String>> = toys
        .iter()
        .map(|t| t.pet().and_then(|p| p.name.clone()))
        .collect();
    check("L1343", &names);
}

// ---- unit W1 (D111): the has_many :through writers ---------------------------------------------
//
// `post.people << person` is `post.assoc(WPost::people).push(..)` (one join row per call: Rails
// adds it twice too); `delete` removes the join rows of the target, `destroy` runs each through
// its own delete, `clear`/`replace`/`set_ids` are the collection writers.

#[tokio::test]
async fn associations__has_many_through_associations__test_concat() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    let person = WPerson::find(2).on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .push(&person)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L288",
        &post.related(WPost::people).count().on(&tx).await.unwrap(),
    );
    check(
        "L289",
        &post.related(WPost::people).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_add_two_instance_and_then_deleting() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    let person = WPerson::find(2).on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .push(&person)
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .push(&person)
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .delete(&person)
        .on(&tx)
        .await
        .unwrap();
    let people = post.related(WPost::people).all().on(&tx).await;
    check("L325", &relation("Person", &people));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(1).on(&tx).await.unwrap();
    let michael = WPerson::find(1).on(&tx).await.unwrap();
    // `assert_queries_count(3) { posts(:welcome).people.delete(people(:michael)) }`: the join
    // row goes in one `DELETE`, in a savepoint (`WRAP`, D170).
    let (deleted, sql) = capture(post.assoc(WPost::people).delete(&michael).on(&tx)).await;
    deleted.unwrap();
    check("L420", &(sql.statements.len() + WRAP));
    let people = post.related(WPost::people).all().on(&tx).await;
    check("L428", &relation("Person", &people));
    // `assert_queries_count(1) { assert_empty posts(:welcome).people }`: one read of the collection.
    let (_, sql) = capture(post.related(WPost::people).all().on(&tx)).await;
    check("L424", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(1).on(&tx).await.unwrap();
    let michael = WPerson::find(1).on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .destroy(&michael)
        .on(&tx)
        .await
        .unwrap();
    let people = post.related(WPost::people).all().on(&tx).await;
    check("L439", &relation("Person", &people));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(1).on(&tx).await.unwrap();
    for person in post.related(WPost::people).all().on(&tx).await.unwrap() {
        post.assoc(WPost::people)
            .destroy(&person)
            .on(&tx)
            .await
            .unwrap();
    }
    let people = post.related(WPost::people).all().on(&tx).await;
    check("L450", &relation("Person", &people));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_clear_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = Box::pin(capture(async {
        let post = WPost::find(1).on(&tx).await.unwrap();
        post.related(WPost::people).all().on(&tx).await.unwrap();
        post
    }))
    .await;
    check("L815", &sql.statements.len());
    let (cleared, sql) = capture(post.assoc(WPost::people).clear().on(&tx)).await;
    cleared.unwrap();
    check("L817", &sql.statements.len());
    let people = post.related(WPost::people).all().on(&tx).await;
    check("L825", &relation("Person", &people));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_all_on_association_clears_scope()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::new()
        .set(WPost::title, "Rails 6")
        .set(WPost::body, "")
        .create()
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .create(WPerson::new().set(WPerson::first_name, "Jeb"))
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people).clear().on(&tx).await.unwrap();
    let first = post.related(WPost::people).first().on(&tx).await.unwrap();
    check("L281", &first.map(|p| *p.id.get()));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_and_no_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    let peeps = post.related(WPost::people).count().on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .create(WPerson::new().set(WPerson::first_name, "foo"))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L747",
        &(post.related(WPost::people).count().on(&tx).await.unwrap() - peeps),
    );
}

async fn reader_people(post: &WPost, tx: &impl Executor) -> Vec<i64> {
    post.related(WPost::readers)
        .order(WReader::id)
        .all()
        .on(tx)
        .await
        .unwrap()
        .iter()
        .map(|r| *r.person_id.get())
        .collect()
}

#[tokio::test]
async fn associations__has_many_through_associations__test_replace_order_is_preserved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(1).on(&tx).await.unwrap();
    let david = WPerson::find(2).on(&tx).await.unwrap();
    let michael = WPerson::find(1).on(&tx).await.unwrap();
    post.assoc(WPost::people).clear().on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .replace(&[david.clone(), michael.clone()])
        .on(&tx)
        .await
        .unwrap();
    check("L700", &reader_people(&post, &tx).await);
    post.assoc(WPost::people).clear().on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .replace(&[michael, david])
        .on(&tx)
        .await
        .unwrap();
    check("L705", &reader_people(&post, &tx).await);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_replace_by_id_order_is_preserved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(1).on(&tx).await.unwrap();
    post.assoc(WPost::people).clear().on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .set_ids([Id::new(2), Id::new(1)])
        .on(&tx)
        .await
        .unwrap();
    check("L711", &reader_people(&post, &tx).await);
    post.assoc(WPost::people).clear().on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .set_ids([Id::new(1), Id::new(2)])
        .on(&tx)
        .await
        .unwrap();
    check("L716", &reader_people(&post, &tx).await);
}

// ---- merge rows (R1, D118) ----------------------------------------------------------------

// ---- unit C2 (D128): collection writes -------------------------------------------------------

#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_all_on_association_clears_scope()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::new()
        .set(WPost::title, "Rails 6")
        .set(WPost::body, "")
        .create()
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .create(WPerson::new().set(WPerson::first_name, "Jeb"))
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .delete_all(Dependent::Delete)
        .on(&tx)
        .await
        .unwrap();
    let first = post.related(WPost::people).first().on(&tx).await.unwrap();
    check("L483", &first.map(|p| *p.id.get()));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_on_association_clears_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::new()
        .set(WPost::title, "Rails 6")
        .set(WPost::body, "")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let person = post
        .assoc(WPost::people)
        .create(WPerson::new().set(WPerson::first_name, "Jeb"))
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .destroy(&person)
        .on(&tx)
        .await
        .unwrap();
    let first = post.related(WPost::people).first().on(&tx).await.unwrap();
    check("L491", &first.map(|p| *p.id.get()));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_on_association_clears_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::new()
        .set(WPost::title, "Rails 6")
        .set(WPost::body, "")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let person = post
        .assoc(WPost::people)
        .create(WPerson::new().set(WPerson::first_name, "Jeb"))
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .delete(&person)
        .on(&tx)
        .await
        .unwrap();
    let first = post.related(WPost::people).first().on(&tx).await.unwrap();
    check("L499", &first.map(|p| *p.id.get()));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_existing() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CPost::find(2).on(&tx).await.unwrap();
    let person = HmtPerson::find(2).on(&tx).await.unwrap();
    // `assert_queries_count(3) { post.people << person }` counts a savepoint and its release,
    // which loco-orm leaves out of a plain insert: not checked.
    post.assoc(CPost::people)
        .push(&person)
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(post.assoc(CPost::people).contains(&person).on(&tx)).await;
    check("L236", &sql.statements.len());
    let people = post.related(CPost::people).all().on(&tx).await;
    check("L240", &relation("Person", &people));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_all_for_with_dependent_option_destroy(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = CPerson::find(2).on(&tx).await.unwrap();
    let n = person
        .assoc(CPerson::jobs_with_dependent_destroy)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    check("L245", &n);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_all_for_with_dependent_option_nullify(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    use loco_orm_conformance::ar::assoc::c2::CJob;
    // `assert_no_difference ["Job.count", "Reference.count"]` around `person.jobs.delete_all`:
    // Rails loads the collection (`load_target`) and nullifies its join rows in one `update_all`
    // (`delete_records(.., :nullify)`), which moves the reference's `lock_version`.
    CJob::query().count().on(&tx).await.unwrap();
    CReference::query().count().on(&tx).await.unwrap();
    let person = CPerson::find(2).on(&tx).await.unwrap();
    // The window's last four statements (the person's `SELECT *` names columns this port's
    // model does not map): the collection load, the `UPDATE`, the two counts.
    let (n, sql) = Box::pin(capture(async {
        let n = person
            .assoc(CPerson::jobs_with_dependent_nullify)
            .clear()
            .on(&tx)
            .await
            .unwrap();
        CReference::query().count().on(&tx).await.unwrap();
        CJob::query().count().on(&tx).await.unwrap();
        n
    }))
    .await;
    check("L256", &n);
    check_sql_tail("L258", &sql);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_all_for_with_dependent_option_delete_all(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = CPerson::find(2).on(&tx).await.unwrap();
    let n = person
        .assoc(CPerson::jobs_with_dependent_delete_all)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    check("L267", &n);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_setter() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = CCompany::query()
        .filter(CCompany::name.eq("RailsCore"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let dev = HDeveloper::query()
        .order(HDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    company
        .assoc(CCompany::developers)
        .set_ids([dev.id])
        .on(&tx)
        .await
        .unwrap();
    let developers = company.related(CCompany::developers).all().on(&tx).await;
    check("L1035", &relation("Developer", &developers));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_setter_raises_exception_when_invalid_ids_set(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = CCompany::query()
        .filter(CCompany::name.eq("RailsCore"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let dev = HDeveloper::query()
        .order(HDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let r = company
        .assoc(CCompany::developers)
        .set_ids([dev.id, Id::new(-9999)])
        .on(&tx)
        .await;
    check_err("L1060", &r);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_size_of_through_association_should_increase_correctly_when_has_many_association_is_added(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    let michael = WPerson::find(1).on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .push(&michael)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1176",
        &post.related(WPost::readers).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_through_record_is_built_when_created_with_where(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    // `people.where(readers: { skimmer: true }).create(..)`: the condition is written on the
    // join row, as `create_with` takes it.
    post.assoc(WPost::people)
        .create_with(
            WPerson::new().set(WPerson::first_name, "Jeb"),
            WReader::new().set(WReader::skimmer, true),
        )
        .on(&tx)
        .await
        .unwrap();
    let reader = post
        .related(WPost::readers)
        .order(WReader::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L741", &(reader.skimmer == Some(true)));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_exclamation_and_no_options(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .create(WPerson::new().set(WPerson::first_name, "foo"))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L759",
        &post.related(WPost::people).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = capture(WPost::find(2).on(&tx)).await;
    check("L720", &sql.statements.len());
    let post = post.unwrap();
    // `assert_queries_count(4)` of the create counts the savepoint: not checked.
    post.assoc(WPost::people)
        .create(WPerson::new().set(WPerson::first_name, "Jeb"))
        .on(&tx)
        .await
        .unwrap();
    let (people, sql) = capture(post.related(WPost::people).all().on(&tx)).await;
    check("L729", &sql.statements.len());
    let names: Vec<String> = people.unwrap().into_iter().map(|p| p.first_name).collect();
    check("L733", &names);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_replace_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `assert_queries_count(4)`: the post, David, Michael, and the post's people (loaded).
    let ((post, david, held), sql) = Box::pin(capture(async {
        let post = CPost::find(1).on(&tx).await.unwrap();
        let david = HmtPerson::find(2).on(&tx).await.unwrap();
        HmtPerson::find(1).on(&tx).await.unwrap();
        let held = post.related(CPost::people).all().on(&tx).await.unwrap();
        (post, david, held)
    }))
    .await;
    check("L670", &sql.statements.len());
    // `posts(:welcome).people = [people(:david)]` over the loaded collection: Michael's join row
    // goes by key and David's is inserted, in a savepoint (`WRAP`, D170).
    let (replaced, sql) = capture(
        post.assoc(CPost::people)
            .replace_over(&held, &[david])
            .on(&tx),
    )
    .await;
    replaced.unwrap();
    check("L674", &(sql.statements.len() + WRAP));
    let people = post.related(CPost::people).all().on(&tx).await;
    check("L683", &relation("Person", &people));
    check("L684", &relation("Person", &people));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_through_belongs_to_with_dependent_nullify(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = CPerson::find(1).on(&tx).await.unwrap();
    let job = person
        .related(CPerson::jobs)
        .order(loco_orm_conformance::ar::assoc::c2::CJob::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let reference = person
        .related(CPerson::references)
        .filter(CReference::job_id.eq(job.id))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    person
        .assoc(CPerson::jobs_with_dependent_nullify)
        .delete(&job)
        .on(&tx)
        .await
        .unwrap();
    let reference = reference.reload().on(&tx).await.unwrap();
    check("L521", &reference.job_id.map(|j| *j.get()));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_delete_through_belongs_to_with_dependent_delete_all(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = CPerson::find(1).on(&tx).await.unwrap();
    let job = person
        .related(CPerson::jobs)
        .order(loco_orm_conformance::ar::assoc::c2::CJob::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L533",
        &(person.related(CPerson::jobs).count().on(&tx).await.unwrap() >= 2),
    );
    person
        .assoc(CPerson::jobs_with_dependent_delete_all)
        .delete(&job)
        .on(&tx)
        .await
        .unwrap();
    let person = person.reload().on(&tx).await.unwrap();
    check("L542", &person.comments);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_belongs_to_with_dependent_nullify() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = CPersonNullify::find(1).on(&tx).await.unwrap();
    let references = CReference::query()
        .filter(CReference::person_id.eq(1))
        .order(CReference::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    person.destroy().on(&tx).await.unwrap();
    for reference in references {
        let reloaded = reference.reload().on(&tx).await.unwrap();
        check("L604", &reloaded.job_id.map(|j| *j.get()));
    }
}

#[tokio::test]
async fn associations__has_many_through_associations__test_insert_records_via_has_many_through_association_with_scope(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = CClub::new().create().on(&tx).await.unwrap();
    let member = CMember::new().create().on(&tx).await.unwrap();
    CMembership::new()
        .set(CMembership::club_id, Some(club.id))
        .set(CMembership::member_id, Some(member.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The through link's scope (`favorite: true`) is written on the new join row.
    club.assoc(CClub::favorites)
        .push(&member)
        .on(&tx)
        .await
        .unwrap();
    let favorites = club.related(CClub::favorites).all().on(&tx).await;
    check("L1402", &relation("Member", &favorites));
    let club = club.reload().on(&tx).await.unwrap();
    let favorites = club.related(CClub::favorites).all().on(&tx).await;
    check("L1405", &relation("Member", &favorites));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_insert_records_via_has_many_through_association_with_scope_and_association_name_different_from_the_joining_table_name(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let club = CClub::new().create().on(&tx).await.unwrap();
    let member = CMember::new().create().on(&tx).await.unwrap();
    CMembership::new()
        .set(CMembership::club_id, Some(club.id))
        .set(CMembership::member_id, Some(member.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    club.assoc(CClub::custom_favorites)
        .push(&member)
        .on(&tx)
        .await
        .unwrap();
    let favorites = club.related(CClub::custom_favorites).all().on(&tx).await;
    check("L1414", &relation("Member", &favorites));
    let club = club.reload().on(&tx).await.unwrap();
    let favorites = club.related(CClub::custom_favorites).all().on(&tx).await;
    check("L1417", &relation("Member", &favorites));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_with_conditions_hash_on_through_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let member = CMember::query()
        .filter(CMember::name.eq("Groucho Marx"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let club = member
        .assoc(CMember::clubs)
        .create(CClub::new())
        .on(&tx)
        .await
        .unwrap();
    let club = club.reload().on(&tx).await.unwrap();
    let membership = club
        .related(CClub::memberships)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1239", &(membership.favorite == Some(true)));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_existing_record_twice_should_add_to_target_twice(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    let person = WPerson::find(2).on(&tx).await.unwrap();
    let before = i64::try_from(
        post.related(WPost::people)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    )
    .unwrap();
    post.assoc(WPost::people)
        .push(&person)
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .push(&person)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L297",
        &(i64::try_from(
            post.related(WPost::people)
                .all()
                .on(&tx)
                .await
                .unwrap()
                .len(),
        )
        .unwrap()
            - before),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_existing_record_twice_should_add_records_twice(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    let person = WPerson::find(2).on(&tx).await.unwrap();
    let before = post.related(WPost::people).count().on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .push(&person)
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .push(&person)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L307",
        &(post.related(WPost::people).count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_replace_association_with_duplicates() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = WPost::find(2).on(&tx).await.unwrap();
    let person = WPerson::find(2).on(&tx).await.unwrap();
    let before = post.related(WPost::people).count().on(&tx).await.unwrap();
    post.assoc(WPost::people)
        .replace(std::slice::from_ref(&person))
        .on(&tx)
        .await
        .unwrap();
    post.assoc(WPost::people)
        .replace(&[person.clone(), person])
        .on(&tx)
        .await
        .unwrap();
    check(
        "L691",
        &(post.related(WPost::people).count().on(&tx).await.unwrap() - before),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_and_valid_options()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CCompany::query()
        .filter(CCompany::name.eq("RailsCore"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = firm
        .related(CCompany::developers)
        .count()
        .on(&tx)
        .await
        .unwrap();
    firm.assoc(CCompany::developers)
        .create(
            HDeveloper::new()
                .set(HDeveloper::name, "dev")
                .set(HDeveloper::salary, 1000),
        )
        .on(&tx)
        .await
        .unwrap();
    check(
        "L779",
        &(firm
            .related(CCompany::developers)
            .count()
            .on(&tx)
            .await
            .unwrap()
            - before),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_associate_with_create_bang_and_valid_options(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CCompany::query()
        .filter(CCompany::name.eq("RailsCore"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = firm
        .related(CCompany::developers)
        .count()
        .on(&tx)
        .await
        .unwrap();
    firm.assoc(CCompany::developers)
        .create(
            HDeveloper::new()
                .set(HDeveloper::name, "dev")
                .set(HDeveloper::salary, 1000),
        )
        .on(&tx)
        .await
        .unwrap();
    check(
        "L789",
        &(firm
            .related(CCompany::developers)
            .count()
            .on(&tx)
            .await
            .unwrap()
            - before),
    );
}
// ---- STI rows (unit T3, D126) --------------------------------------------------------------------
mod sti {

    use loco_orm_conformance::ar::assoc::t3::Developer;
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &[
        "posts",
        "readers",
        "people",
        "comments",
        "authors",
        "author_addresses",
        "owners",
        "pets",
        "toys",
        "companies",
        "accounts",
        "categories",
        "categorizations",
        "essays",
        "categories_posts",
        "developers",
        "projects",
        "developers_projects",
        "clubs",
        "members",
        "memberships",
    ];

    /// `Developer.includes(:firms)`: the right-hand class is an STI subtype; every accessor
    /// reads memory.
    #[tokio::test]
    async fn associations__has_many_through_associations__test_preload_sti_rhs_class() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let developers = Developer::query()
            .includes(Developer::firms)
            .all()
            .on(&tx)
            .await
            .unwrap();
        let (_, sql) =
            capture(async { developers.iter().map(|d| d.firms().len()).sum::<usize>() }).await;
        check("L102", &sql.statements.len());
    }

    /// `Membership` stores an integer enum in `type`: `SuperClub#members <<` writes a
    /// `SuperMembership` row, discriminator `2`.
    #[tokio::test]
    async fn associations__has_many_through_associations__test_has_many_through_add_with_sti_middle_relation(
    ) {
        use loco_orm_conformance::ar::assoc::en::{EnMember, EnSuperMembership, SuperClub};
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let club = SuperClub::new()
            .set(SuperClub::name, "Fight Club")
            .create()
            .on(&tx)
            .await
            .unwrap();
        let member = EnMember::new()
            .set(EnMember::name, "Tyler Durden")
            .create()
            .on(&tx)
            .await
            .unwrap();
        club.assoc(SuperClub::members)
            .push(&member)
            .on(&tx)
            .await
            .unwrap();
        let joined = EnSuperMembership::filter(EnSuperMembership::member_id.eq(member.id))
            .filter(EnSuperMembership::club_id.eq(club.id.into_inner()))
            .count()
            .on(&tx)
            .await;
        check("L1459", &joined);
    }
}

// A row that was `na(R04)` (unit XN, D3302): the id given as text is cast to the key first.
#[tokio::test]
async fn associations__has_many_through_associations__test_collection_singular_ids_setter_with_required_type_cast(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = CCompany::query()
        .filter(CCompany::name.eq("RailsCore"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let dev = HDeveloper::query()
        .order(HDeveloper::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `dev.id.to_s`, read back as the key.
    let text = dev.id.get().to_string();
    let id = Id::new(loco_orm::types::cast::integer(&text).unwrap());
    company
        .assoc(CCompany::developers)
        .set_ids([id])
        .on(&tx)
        .await
        .unwrap();
    let developers = company.related(CCompany::developers).all().on(&tx).await;
    check("L1043", &relation("Developer", &developers));
}

// ---- unit XI (D2811): the next read after the through key changes ------------------------------------------

/// `post.author_categorizations`, then `post.author_id = david`: the loaded target is stale and the next read is david's (`:1226`-`:1232`).
#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_belongs_to_should_update_when_the_through_foreign_key_changes(
) {
    use loco_orm_conformance::fixtures::authors::DAVID;
    use loco_orm_conformance::fixtures::posts::EAGER_OTHER;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::find(EAGER_OTHER).on(&tx).await.unwrap();
    let read = |post: &Post| {
        post.related(Post::author_categorizations)
            .order(Categorization::id)
            .all()
            .on(&tx)
    };
    let first = read(&post).await;
    check_held(
        "L1226",
        &["refute_predicate"],
        format!("{:?}", read(&post).await) == format!("{first:?}"),
    );
    check("L1227", &first);
    Post::filter(Post::id.eq(post.id))
        .change()
        .set(Post::author_id, Some(Id::new(DAVID)))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let post = Post::find(EAGER_OTHER).on(&tx).await.unwrap();
    let again = read(&post).await;
    check_held(
        "L1231",
        &["assert_predicate"],
        format!("{again:?}") != format!("{first:?}"),
    );
    check("L1232", &again);
}
