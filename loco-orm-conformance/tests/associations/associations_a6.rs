//! `associations_test.rb` remainder (unit A6, D185): the `AssociationProxyTest` create-with-block
//! rows, the first `AssociationsTest` finder rows and the `PreloaderTest` rows that preload rows
//! already in hand (`Query::preload_onto`, guide §87).
use crate::common::relation;
use loco_orm_conformance::ar::assoc::a2::{Ship, ShipPart};
use loco_orm_conformance::ar::assoc::a6::{
    AHuman, AInterest, CategoryPost, FirstAuthor, FirstPost, MComment, PComment, PPost,
    SpecialCategory,
};
use loco_orm_conformance::ar::assoc::f1::{Author, AuthorFavorite, Person, Post, Reader};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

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
    let author = Author::find(1).on(&tx).await.unwrap();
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
        .order(AuthorFavorite::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L70", &favs);
}

#[tokio::test]
async fn associations__test_should_construct_new_finder_sql_after_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Person.new(..).readers.to_a`: the person has no key yet, so there is nothing to read.
    let person = Person::new().set(Person::first_name, "clark");
    check(
        "L111",
        &person
            .clone()
            .related(Person::readers)
            .all()
            .on(&tx)
            .await
            .unwrap(),
    );
    let person = person.create().on(&tx).await.unwrap();
    let post = Post::new()
        .set(Post::title, "foo")
        .set(Post::body, "bar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reader = Reader::new()
        .set(Reader::person_id, person.id)
        .set(Reader::post_id, post.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = person
        .related(Person::readers)
        .find(*reader.id.get())
        .on(&tx)
        .await
        .unwrap();
    check("L114", &found);
}

#[tokio::test]
async fn associations__test_create_via_association_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1).on(&tx).await.unwrap();
    // `create(title: ..) { |p| p.body = .. }`: the block's assignment is part of the builder.
    let post = david
        .related(Author::posts)
        .create(
            Post::new()
                .set(Post::title, "New on Edge")
                .set(Post::body, "More cool stuff!"),
        )
        .on(&tx)
        .await
        .unwrap();
    let post = Post::find(*post.id.get()).on(&tx).await.unwrap();
    check("L599", &post.title);
    check("L600", &post.body);
}

#[tokio::test]
async fn associations__test_create_with_bang_via_association_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::find(1).on(&tx).await.unwrap();
    let post = david
        .related(Author::posts)
        .create(
            Post::new()
                .set(Post::title, "New on Edge")
                .set(Post::body, "More cool stuff!"),
        )
        .on(&tx)
        .await
        .unwrap();
    let post = Post::find(*post.id.get()).on(&tx).await.unwrap();
    check("L605", &post.title);
    check("L606", &post.body);
}

#[tokio::test]
async fn associations__test_preload_with_scope() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let post = PPost::find(1).on(&tx).await.unwrap();
    // `Preloader.new(records: [post], associations: :comments, scope: Comment.where(body: ..))`
    let loaded = PPost::query()
        .includes(PPost::comments.filter(PComment::body.eq("Thank you for the welcome")))
        .preload_onto(vec![post])
        .on(&tx)
        .await
        .unwrap();
    // `post.comments.loaded?`: reading them sends no statement.
    let (comments, reads) = capture(async { loaded[0].comments().to_vec() }).await;
    check("L838", &reads.statements.is_empty());
    let comments: loco_orm::Result<Vec<PComment>> = Ok(comments);
    check("L839", &relation("Comment", &comments));
}

#[tokio::test]
async fn associations__test_preload_makes_correct_number_of_queries_on_array() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let post = PPost::find(1).on(&tx).await.unwrap();
    let (_, sql) = capture(async {
        PPost::query()
            .includes(PPost::comments)
            .preload_onto(vec![post])
            .on(&tx)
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
    let post = PPost::find(1).on(&tx).await.unwrap();
    // A relation is read first (one statement), then its comments are preloaded.
    let (_, sql) = Box::pin(capture(async {
        PPost::query()
            .filter(PPost::id.eq(post.id))
            .includes(PPost::comments)
            .all()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L855", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_does_not_concatenate_duplicate_records() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let post = PPost::find(1).on(&tx).await.unwrap();
    post.related(PPost::comments)
        .create(PComment::new().set(PComment::body, "A new comment"))
        .on(&tx)
        .await
        .unwrap();
    // The same post twice in the rows (`post.reload` and `post` are one record in Rails): each
    // copy gets the comments once, not twice.
    let loaded = PPost::query()
        .includes(PPost::comments.order(PComment::id.asc()))
        .preload_onto(vec![post.clone(), post.clone()])
        .on(&tx)
        .await
        .unwrap();
    // `assert_equal post.comments.length, post.comments.count`
    let count = post.related(PPost::comments).count().on(&tx).await.unwrap();
    let length = i64::try_from(loaded[1].comments().len()).unwrap();
    check("L868", &(length == count).then_some(count));
    let comments: loco_orm::Result<Vec<PComment>> = Ok(loaded[1].comments().to_vec());
    check("L869", &relation("Comment", &comments));
}

#[tokio::test]
async fn associations__test_first_works_on_loaded_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = FirstAuthor::find(1).on(&tx).await.unwrap();
    let first = david
        .related(FirstAuthor::first_posts)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L657", &first);
    let mut held = david.assoc(FirstAuthor::first_posts).collection();
    held.reload().on(&tx).await.unwrap();
    check("L657#0", &held.first().cloned());
    check("L658", &held.loaded());
    // The rows are in memory: a further `load` and the read send nothing.
    let (again, sql, control) = Box::pin(capture_counted(async {
        held.load().on(&tx).await.unwrap();
        held.first().cloned()
    }))
    .await;
    check("L657#0", &again);
    check(
        "L659/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_pluck_uses_loaded_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = FirstAuthor::find(1).on(&tx).await.unwrap();
    let titles = david
        .related(FirstAuthor::first_posts)
        .select(FirstPost::title)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L664", &titles);
    let mut held = david.assoc(FirstAuthor::first_posts).collection();
    held.load().on(&tx).await.unwrap();
    check(
        "L664#0",
        &held.iter().map(|p| p.title.clone()).collect::<Vec<_>>(),
    );
    check("L665", &held.loaded());
    // The rows are in memory: a further `load` and the read send nothing.
    let (again, sql, control) = Box::pin(capture_counted(async {
        held.load().on(&tx).await.unwrap();
        held.iter().map(|p| p.title.clone()).collect::<Vec<_>>()
    }))
    .await;
    check("L664#0", &again);
    check(
        "L666/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_pick_uses_loaded_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = FirstAuthor::find(1).on(&tx).await.unwrap();
    let title = david
        .related(FirstAuthor::first_posts)
        .select(FirstPost::title)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L671", &title);
    let mut held = david.assoc(FirstAuthor::first_posts).collection();
    held.load().on(&tx).await.unwrap();
    check("L671#0", &held.first().map(|p| p.title.clone()));
    check("L672", &held.loaded());
    // The rows are in memory: a further `load` and the read send nothing.
    let (again, sql, control) = Box::pin(capture_counted(async {
        held.load().on(&tx).await.unwrap();
        held.first().map(|p| p.title.clone())
    }))
    .await;
    check("L671#0", &again);
    check(
        "L673/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_load_most_recent_attributes_for_child_records_marked_for_destruction(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ship = Ship::new()
        .set(Ship::name, "The good ship Dollypop")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let part = ship
        .related(Ship::parts)
        .create(ShipPart::new().set(ShipPart::name, "Mast"))
        .on(&tx)
        .await
        .unwrap();
    // `ship.parts.last.mark_for_destruction`, then `update_columns` behind its back.
    let graph = Graph::of(&ship).has_many(Ship::parts, Destroy(part.clone()));
    ShipPart::query()
        .filter(ShipPart::id.eq(part.id))
        .change()
        .set(ShipPart::name, "Deck")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let target = graph.load_target(Ship::parts).on(&tx).await.unwrap();
    let (stored, marked) = &target.stored[0];
    // The row that was read keeps the mark.
    check("L85", &marked.then_some(&stored.name));
}

#[tokio::test]
async fn associations__test_loading_the_association_target_should_keep_child_records_marked_for_destruction(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ship = Ship::new()
        .set(Ship::name, "The good ship Dollypop")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let part = ship
        .related(Ship::parts)
        .create(ShipPart::new().set(ShipPart::name, "Mast"))
        .on(&tx)
        .await
        .unwrap();
    // `part.mark_for_destruction`: the stored part is queued for destruction on the pending
    // target of `ship.parts` (D519); the read target keeps the flag.
    let graph = Graph::of(&ship).has_many(Ship::parts, Destroy(part));
    let targets = graph.targets(Ship::parts);
    check("L77", &targets[0].marked_for_destruction());
}

#[tokio::test]
async fn associations__test_inverses_get_set_of_subsets_of_the_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let human = AHuman::new().create().on(&tx).await.unwrap();
    AInterest::new()
        .set(AInterest::human_id, human.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let human = AHuman::find(*human.id.get()).on(&tx).await.unwrap();
    // `human.interests.where("1=1").first.human`: the declared inverse fills it without another statement.
    let (interest, sql) = capture(async {
        human
            .related(AHuman::interests)
            .filter(loco_orm::raw::condition("1=1"))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    check("L650/3:assert_equal", &sql.statements.len());
    check("L650/0:assert_equal", &interest.human());
}

#[tokio::test]
async fn associations__test_preload_grouped_queries_of_middle_records() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let comments = MComment::query()
        .filter(MComment::id.in_list([Id::new(6), Id::new(7)]))
        .order(MComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let (_, sql) = capture(async {
        MComment::query()
            .includes(MComment::author)
            .includes(MComment::ordinary_post)
            .preload_onto(comments)
            .on(&tx)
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
    let post = PPost::find(1).on(&tx).await.unwrap();
    // `post.categories.create!(name: "Normal")` and `post.special_categories.create!(..)`: a
    // category and its `categories_posts` join row.
    let normal = SpecialCategory::new()
        .set(SpecialCategory::name, "Normal")
        .create()
        .on(&tx)
        .await
        .unwrap();
    CategoryPost::new()
        .set(CategoryPost::category_id, normal.id)
        .set(CategoryPost::post_id, post.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let special = SpecialCategory::new()
        .set(SpecialCategory::name, "Special")
        .set(SpecialCategory::type_, "SpecialCategory")
        .create()
        .on(&tx)
        .await
        .unwrap();
    CategoryPost::new()
        .set(CategoryPost::category_id, special.id)
        .set(CategoryPost::post_id, post.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let loaded = PPost::query()
        .includes(
            PPost::hmt_special_categories
                .filter(SpecialCategory::type_.eq("SpecialCategory"))
                .filter(SpecialCategory::name.is_not_null()),
        )
        .preload_onto(vec![post])
        .on(&tx)
        .await
        .unwrap();
    check(
        "L880",
        &i64::try_from(loaded[0].hmt_special_categories().len()).unwrap(),
    );
    let cats: loco_orm::Result<Vec<SpecialCategory>> =
        Ok(loaded[0].hmt_special_categories().to_vec());
    check("L881", &relation("SpecialCategory", &cats));
}
