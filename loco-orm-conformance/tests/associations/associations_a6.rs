//! `associations_test.rb` remainder (unit A6, D185): the `AssociationProxyTest` create-with-block
//! rows, the first `AssociationsTest` finder rows and the `PreloaderTest` rows that preload rows
//! already in hand (`Query::preload`, guide §87).
use crate::common::relation;
use loco_orm_conformance::ar::assoc::a2::{Ship, ShipPart};
use loco_orm_conformance::ar::assoc::a6::{
    CategoryPost, FirstAuthor, FirstPost, MComment, PComment, PPost, SpecialCategory,
};
use loco_orm_conformance::ar::assoc::f1::{Author, AuthorFavorite, Comment, Person, Post, Reader};
use loco_orm_conformance::ar::assoc::i1::{Human, Interest};
use loco_orm_conformance::prelude::*;

/// `PreloaderTest`'s fixtures (`associations_test.rb:827`) that the ported rows read.
const PRELOAD_FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "categories",
    "tags",
    "taggings",
];

const FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "developers",
    "projects",
    "developers_projects",
    "computers",
    "people",
    "readers",
    "authors",
    "author_addresses",
    "author_favorites",
    "comments",
    "posts",
];

#[tokio::test]
async fn associations__test_subselect() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::find(1, &tx).await.unwrap();
    // `author.author_favorites.where(author: Author.where(id: author.id))`
    let favs = author
        .related(Author::author_favorites)
        .filter(
            AuthorFavorite::author_id.in_query(
                Author::query()
                    .filter(Author::id.eq(author.id))
                    .select(Author::id),
            ),
        )
        .order_by(AuthorFavorite::id.asc())
        .all(&tx)
        .await
        .unwrap();
    check("L70", &favs);
}

#[tokio::test]
async fn associations__test_should_construct_new_finder_sql_after_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // L111 reads `readers` of an unsaved `Person.new` (empty): an unsaved owner has no typed
    // form (D128, R17), so only the finder after the create (L114) is asserted.
    let person = Person::new().first_name("clark").create(&tx).await.unwrap();
    let post = Post::new()
        .title("foo")
        .body("bar")
        .create(&tx)
        .await
        .unwrap();
    let reader = Reader::new()
        .person_id(person.id)
        .post_id(post.id)
        .create(&tx)
        .await
        .unwrap();
    let found = person
        .related(Person::readers)
        .find(*reader.id.get(), &tx)
        .await
        .unwrap();
    check("L114", &found);
}

#[tokio::test]
async fn associations__test_create_via_association_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1, &tx).await.unwrap();
    // `create(title: ..) { |p| p.body = .. }`: the block's assignment is part of the builder.
    let post = david
        .related(Author::posts)
        .create(
            Post::new().title("New on Edge").body("More cool stuff!"),
            &tx,
        )
        .await
        .unwrap();
    let post = Post::find(*post.id.get(), &tx).await.unwrap();
    check("L599", &post.title);
    check("L600", &post.body);
}

#[tokio::test]
async fn associations__test_create_with_bang_via_association_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1, &tx).await.unwrap();
    let post = david
        .related(Author::posts)
        .create(
            Post::new().title("New on Edge").body("More cool stuff!"),
            &tx,
        )
        .await
        .unwrap();
    let post = Post::find(*post.id.get(), &tx).await.unwrap();
    check("L605", &post.title);
    check("L606", &post.body);
}

#[tokio::test]
async fn associations__test_preload_with_scope() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let post = PPost::find(1, &tx).await.unwrap();
    // `Preloader.new(records: [post], associations: :comments, scope: Comment.where(body: ..))`
    let loaded = PPost::query()
        .with(PPost::comments.filter(PComment::body.eq("Thank you for the welcome")))
        .preload(vec![post], &tx)
        .await
        .unwrap();
    let comments: loco_orm::Result<Vec<PComment>> = Ok(loaded[0].comments().to_vec());
    check("L839", &relation("Comment", &comments));
}

#[tokio::test]
async fn associations__test_preload_makes_correct_number_of_queries_on_array() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let post = PPost::find(1, &tx).await.unwrap();
    let (_, sql) = capture(async {
        PPost::query()
            .with(PPost::comments)
            .preload(vec![post], &tx)
            .await
            .unwrap()
    })
    .await;
    check("L845", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_makes_correct_number_of_queries_on_relation() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let post = PPost::find(1, &tx).await.unwrap();
    // A relation is read first (one statement), then its comments are preloaded.
    let (_, sql) = capture(async {
        PPost::query()
            .filter(PPost::id.eq(post.id))
            .with(PPost::comments)
            .all(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L855", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_does_not_concatenate_duplicate_records() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let post = PPost::find(1, &tx).await.unwrap();
    post.related(PPost::comments)
        .create(PComment::new().body("A new comment"), &tx)
        .await
        .unwrap();
    let loaded = PPost::query()
        .with(PPost::comments.order_by(PComment::id.asc()))
        .preload(vec![post.clone()], &tx)
        .await
        .unwrap();
    check("L868", &(loaded[0].comments().len() as i64));
    let comments: loco_orm::Result<Vec<PComment>> = Ok(loaded[0].comments().to_vec());
    check("L869", &relation("Comment", &comments));
}

/// `has_many :first_posts, -> { where(id: 1) }` of an author (`author.rb`).
fn first_posts(david: &FirstAuthor) -> Query<FirstPost> {
    david
        .related(FirstAuthor::first_posts)
        .filter(FirstPost::id.eq(Id::new(1)))
}

#[tokio::test]
async fn associations__test_first_works_on_loaded_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = FirstAuthor::find(1, &tx).await.unwrap();
    let first = first_posts(&david)
        .order_by(FirstPost::id.asc())
        .first(&tx)
        .await
        .unwrap();
    check("L657", &first);
    // O1: L659 `assert_no_queries { david.first_posts.first! }` over the loaded target: the
    // accessor is sync by type (D178).
}

#[tokio::test]
async fn associations__test_pluck_uses_loaded_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = FirstAuthor::find(1, &tx).await.unwrap();
    let titles = first_posts(&david)
        .select(FirstPost::title)
        .all(&tx)
        .await
        .unwrap();
    check("L664", &titles);
    // O1: L666 `assert_no_queries { david.first_posts.pluck(:title) }` (loaded target, D178).
}

#[tokio::test]
async fn associations__test_pick_uses_loaded_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = FirstAuthor::find(1, &tx).await.unwrap();
    let title = first_posts(&david)
        .select(FirstPost::title)
        .first(&tx)
        .await
        .unwrap();
    check("L671", &title);
    // O1: L673 `assert_no_queries { david.first_posts.pick(:title) }` (loaded target, D178).
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_load_most_recent_attributes_for_child_records_marked_for_destruction(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ship = Ship::new()
        .name("The good ship Dollypop")
        .create(&tx)
        .await
        .unwrap();
    let part = ship
        .related(Ship::plain_parts)
        .create(ShipPart::new().name("Mast"), &tx)
        .await
        .unwrap();
    // `mark_for_destruction` is an in-memory flag; the row asserts that the target read after
    // an out-of-band `update_columns` shows the stored attributes.
    ShipPart::query()
        .filter(ShipPart::id.eq(part.id))
        .change()
        .name("Deck")
        .update_all(&tx)
        .await
        .unwrap();
    let parts = ship
        .related(Ship::plain_parts)
        .order_by(ShipPart::id.asc())
        .all(&tx)
        .await
        .unwrap();
    check("L85", &parts[0].name);
}

#[tokio::test]
async fn associations__test_inverses_get_set_of_subsets_of_the_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = Human::new().create(&tx).await.unwrap();
    Interest::new()
        .human_id(human.id)
        .create(&tx)
        .await
        .unwrap();
    let human = Human::find(*human.id.get(), &tx).await.unwrap();
    let (_, sql) = capture(async {
        human
            .related(Human::interests)
            .order_by(Interest::id.asc())
            .first(&tx)
            .await
            .unwrap()
    })
    .await;
    // O1: the `assert_equal human, ...first.human` value sits inside the counted block.
    check("L650", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_of_middle_records() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let comments = MComment::query()
        .filter(MComment::id.in_list([Id::new(6), Id::new(7)]))
        .order_by(MComment::id.asc())
        .all(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        MComment::query()
            .with(MComment::author)
            .with(MComment::ordinary_post)
            .preload(comments, &tx)
            .await
            .unwrap()
    })
    .await;
    check("L917", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_for_hmt_with_conditions() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let post = PPost::find(1, &tx).await.unwrap();
    // `post.categories.create!(name: "Normal")` and `post.special_categories.create!(..)`: a
    // category and its `categories_posts` join row.
    let normal = SpecialCategory::new()
        .name("Normal")
        .create(&tx)
        .await
        .unwrap();
    CategoryPost::new()
        .category_id(normal.id)
        .post_id(post.id)
        .create(&tx)
        .await
        .unwrap();
    let special = SpecialCategory::new()
        .name("Special")
        .type_("SpecialCategory")
        .create(&tx)
        .await
        .unwrap();
    CategoryPost::new()
        .category_id(special.id)
        .post_id(post.id)
        .create(&tx)
        .await
        .unwrap();
    // `has_many :hmt_special_categories, -> { where.not(name: nil) }, class_name: "SpecialCategory"`;
    // the STI class reads `type = 'SpecialCategory'`.
    let loaded = PPost::query()
        .with(
            PPost::hmt_special_categories
                .filter(SpecialCategory::type_.eq("SpecialCategory"))
                .filter(SpecialCategory::name.is_not_null()),
        )
        .preload(vec![post], &tx)
        .await
        .unwrap();
    check("L880", &(loaded[0].hmt_special_categories().len() as i64));
    let cats: loco_orm::Result<Vec<SpecialCategory>> =
        Ok(loaded[0].hmt_special_categories().to_vec());
    check("L881", &relation("SpecialCategory", &cats));
}
