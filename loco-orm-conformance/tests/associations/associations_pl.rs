//! Unit PL (D207): `Preloader` over rows already in hand with `available` target rows, rows of two
//! models loaded together, and an optional polymorphic `belongs_to`.
//!
//! `Preloader.new(records:, associations:, available_records:)` is `Preloader::on(rows)
//! .with(Relation.available(pool))`: the pool is per relation (guide §109). Rails' object identity
//! (`assert_same`) is the value of the loaded row, and `loaded?` marks are not asserted: a loaded
//! row is a different type (`post::With<..>`). An `assert_no_queries` block that holds the
//! preload is the statements the preload sent; one that reads loaded accessors holds no value of
//! ours (D178).
use loco_orm_conformance::ar::assoc::j1::{Post, Tagging};
use loco_orm_conformance::ar::pl::*;
use loco_orm_conformance::prelude::*;

/// `PreloaderTest`'s fixtures (`associations_test.rb:827`) the rows read.
const PRELOAD_FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "books",
    "authors",
    "tags",
    "taggings",
    "essays",
    "categories",
    "author_addresses",
];

const WELCOME: i64 = 1;
const DAVID: i64 = 1;
const MARY: i64 = 2;
const BOB: i64 = 3;
const MISC_BY_BOB: i64 = 8;
const MISC_BY_MARY: i64 = 9;

/// A post and its author, by key.
async fn post(id: i64, tx: &impl Primary) -> PlPost {
    PlPost::find(id, tx).await.unwrap()
}

async fn author(id: i64, tx: &impl Primary) -> PlAuthor {
    PlAuthor::find(id, tx).await.unwrap()
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let book = PlBook::find(1, &tx).await.unwrap();
    let welcome = post(WELCOME, &tx).await;
    // One statement reads the authors of a book and of a post.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![book])
            .with(PlBook::author)
            .also(Preloader::on(vec![welcome]).with(PlPost::author))
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L888", &sql.statements.len());
    check("L888/1:assert_equal", &sql.statements.len());
    // `assert_no_queries { book.author; post.author }` reads loaded accessors: no value of ours.
    let (books, posts) = loaded;
    same(
        books[0].author().map(|a| a.id),
        posts[0].author().map(|a| a.id),
    );
}

/// A pair of values that must be equal: Rails reads both off one author.
fn same<T: PartialEq + std::fmt::Debug>(a: T, b: T) {
    if a != b {
        panic!("{a:?} != {b:?}");
    }
}

#[tokio::test]
async fn associations__test_preload_with_available_records() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(WELCOME, &tx).await;
    let david = author(DAVID, &tx).await;
    // The author is in hand: no statement.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![welcome])
            .with(PlPost::author.available([david]))
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1292", &sql.statements.len());
    check("L1292/2:assert_same", &loaded[0].author());
    check("L1292/5:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_with_available_records_sti() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    // `book.essay = EssaySpecial.create!`: the essay is a row of `essays` keyed to the book.
    let book = PlBook::new().create(&tx).await.unwrap();
    let essay_special = PlEssay::new()
        .type_("EssaySpecial".to_string())
        .book_id(book.id)
        .create(&tx)
        .await
        .unwrap();
    let book = PlBook::find(book.id, &tx).await.unwrap();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![book])
            .with(PlBook::essay.available([essay_special.clone()]))
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1309", &sql.statements.len());
    check("L1309/1:assert_equal", &sql.statements.len());
    check("L1314", &loaded[0].essay());
}

#[tokio::test]
async fn associations__test_preload_with_only_some_records_available() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let bob_post = post(MISC_BY_BOB, &tx).await;
    let mary_post = post(MISC_BY_MARY, &tx).await;
    let bob = author(BOB, &tx).await;
    let (loaded, sql) = capture(async {
        Preloader::on(vec![bob_post, mary_post])
            .with(PlPost::author.available([bob]))
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1323", &sql.statements.len());
    check("L1323/1:assert_equal", &sql.statements.len());
    check("L1327/0:assert_same", &loaded[0].author());
    check("L1327/2:assert_equal", &loaded[1].author());
}

#[tokio::test]
async fn associations__test_preload_with_some_records_already_loaded() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let bob_post = post(MISC_BY_BOB, &tx).await;
    let mary_post = post(MISC_BY_MARY, &tx).await;
    // `bob = bob_post.author`: that post's author is loaded already.
    let loaded_bob = Preloader::on(vec![bob_post.clone()])
        .with(PlPost::author)
        .run(&tx)
        .await
        .unwrap();
    let bob = loaded_bob[0].author().cloned().unwrap();
    let (loaded, sql) = capture(async {
        Preloader::on(vec![bob_post, mary_post])
            .with(PlPost::author.available([bob]))
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1342", &sql.statements.len());
    check("L1342/1:assert_equal", &sql.statements.len());
    check("L1346/0:assert_same", &loaded[0].author());
    check("L1346/2:assert_equal", &loaded[1].author());
}

#[tokio::test]
async fn associations__test_preload_with_available_records_with_multiple_classes() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let essay = PlEssay::filter(PlEssay::name.eq("A Modest Proposal"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let general = PlCategory::find(1, &tx).await.unwrap();
    let david = author(DAVID, &tx).await;
    // A pool holds rows of two classes: one `available` per relation.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![essay])
            .with(PlEssay::category.available([general]))
            .with(PlEssay::author.available([david]))
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1389", &sql.statements.len());
    check("L1389/9:assert_equal", &sql.statements.len());
    check("L1389/4:assert_same", &loaded[0].category());
    check("L1389/6:assert_same", &loaded[0].author());
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_scoped() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(WELCOME, &tx).await;
    let david = author(DAVID, &tx).await;
    // A scope on the preload reads the author: the pool is not used.
    let (_, sql) = capture(async {
        Preloader::on(vec![welcome])
            .with(
                PlPost::author
                    .filter(PlAuthor::name.eq("David"))
                    .available([david]),
            )
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1403", &sql.statements.len());
    check("L1403/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_collection() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(WELCOME, &tx).await;
    // A `has_many` has no pool (`PlPost::comments.available(..)` does not compile): it is read.
    let (_, sql) = capture(async {
        Preloader::on(vec![welcome])
            .with(PlPost::comments)
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1415", &sql.statements.len());
    check("L1415/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_incomplete() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(WELCOME, &tx).await;
    let bob = author(BOB, &tx).await;
    // The pool holds another author: the key of the post's author is read.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![welcome])
            .with(PlPost::author.available([bob]))
            .run(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1428", &sql.statements.len());
    check("L1428/1:assert_equal", &sql.statements.len());
    check("L1432/2:assert_equal", &loaded[0].author());
}

// ---- an optional polymorphic reference ------------------------------------------------

/// `JoinModelTest`'s fixtures (`join_model_test.rb:25`).
const JOIN_FIXTURES: &[&str] = &[
    "posts",
    "authors",
    "author_addresses",
    "categories",
    "categorizations",
    "comments",
    "tags",
    "taggings",
    "author_favorites",
    "vertices",
    "items",
    "books",
    "edges",
];

#[tokio::test]
async fn associations__join_model__test_delete_polymorphic_has_many_with_nullify() {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME, &tx).await.unwrap();
    check(
        "L200",
        &welcome.related(Post::taggings).count(&tx).await.unwrap(),
    );
    let first = welcome
        .related(Post::taggings)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let stored = Tagging::find(first.id.into_inner(), &tx).await.unwrap();
    stored
        .change()
        .taggable_type("PostWithHasManyNullify".to_string())
        .update(&tx)
        .await
        .unwrap();
    let post = PlPostMany::find(WELCOME, &tx).await.unwrap();
    post.delete(&tx).await.unwrap();
    // The taggings stay, with no reference.
    check("L206", &Tagging::query().count(&tx).await.unwrap());
    check(
        "L207",
        &welcome.related(Post::taggings).count(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_delete_polymorphic_has_one_with_nullify() {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME, &tx).await.unwrap();
    let tagging = welcome.related(Post::tagging).first(&tx).await.unwrap();
    check("L223", &tagging);
    let stored = Tagging::find(tagging.unwrap().id.into_inner(), &tx)
        .await
        .unwrap();
    stored
        .change()
        .taggable_type("PostWithHasOneNullify".to_string())
        .update(&tx)
        .await
        .unwrap();
    let post = PlPostOne::find(WELCOME, &tx).await.unwrap();
    post.delete(&tx).await.unwrap();
    check("L229", &Tagging::query().count(&tx).await.unwrap());
    check(
        "L231",
        &welcome.related(Post::tagging).first(&tx).await.unwrap(),
    );
}

/// `EagerAssociationTest`'s fixtures that the sponsor rows read (`eager_test.rb:52`).
const EAGER_FIXTURES: &[&str] = &["sponsors", "members", "clubs", "memberships"];

/// `sponsors(:moustache_club_sponsor_for_groucho)`.
async fn groucho_sponsor(tx: &impl Primary) -> PlSponsor {
    PlSponsor::filter(PlSponsor::sponsorable.eq(PlSponsorable::PlMember(Id::new(1))))
        .first(tx)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn associations__eager__test_finding_with_includes_on_null_belongs_to_polymorphic_association(
) {
    let cx = Cx::new(EAGER_FIXTURES).await;
    let tx = cx.tx().await;
    let sponsor = groucho_sponsor(&tx).await;
    let sponsor = sponsor
        .change()
        .sponsorable(None)
        .update(&tx)
        .await
        .unwrap();
    let (found, sql) = capture(async {
        PlSponsor::query()
            .with(PlSponsor::sponsorable)
            .find(sponsor.id, &tx)
            .await
            .unwrap()
    })
    .await;
    check("L358", &sql.statements.len());
    check("L358/1:assert_equal", &sql.statements.len());
    check(
        "L359/0:assert_nil",
        &found.sponsorable().map(|record| format!("{record:?}")),
    );
}

#[tokio::test]
async fn associations__eager__test_finding_with_includes_on_empty_polymorphic_type_column() {
    let cx = Cx::new(EAGER_FIXTURES).await;
    let tx = cx.tx().await;
    let sponsor = groucho_sponsor(&tx).await;
    // `sponsor.update!(sponsorable_type: "", sponsorable_id: nil)`: the two columns as they are.
    PlSponsorRaw::find(sponsor.id.into_inner(), &tx)
        .await
        .unwrap()
        .change()
        .sponsorable_type("".to_string())
        .sponsorable_id(None)
        .update(&tx)
        .await
        .unwrap();
    let (found, sql) = capture(async {
        PlSponsor::query()
            .with(PlSponsor::sponsorable)
            .find(sponsor.id, &tx)
            .await
            .unwrap()
    })
    .await;
    check("L367", &sql.statements.len());
    check("L367/2:assert_equal", &sql.statements.len());
    check(
        "L370/0:assert_nil",
        &found.sponsorable().map(|record| format!("{record:?}")),
    );
}

#[tokio::test]
async fn associations__belongs_to_associations__test_where_on_polymorphic_association_with_nil() {
    let cx = Cx::new(&["comments", "posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    // `Comment.where(author: nil).first` and `where(author: [nil])`: no reference.
    let none = PlComment::filter(PlComment::author.none())
        .order_by(PlComment::id.asc())
        .first(&tx)
        .await
        .unwrap();
    check("L66", &none);
    let array = PlComment::filter(PlComment::author.any_of([None::<PlCommentAuthor>]))
        .order_by(PlComment::id.asc())
        .first(&tx)
        .await
        .unwrap();
    check("L67", &array);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_custom_name_counter_cache() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let car = PlCarPoly::new().create(&tx).await.unwrap();
    let wheel = PlWheel::new().wheelable(car.id).create(&tx).await.unwrap();
    check(
        "L1452",
        &PlCarPoly::find(car.id, &tx).await.unwrap().wheels_count,
    );
    wheel.change().wheelable(None).update(&tx).await.unwrap();
    check(
        "L1456",
        &PlCarPoly::find(car.id, &tx).await.unwrap().wheels_count,
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_updates_counter_cache_without_dependent_option(
) {
    let cx = Cx::new(&[
        "authors",
        "author_addresses",
        "posts",
        "comments",
        "taggings",
        "tags",
    ])
    .await;
    let tx = cx.tx().await;
    let post = PlPostCounted::find(WELCOME, &tx).await.unwrap();
    let before = post.tags_count.unwrap_or(0);
    let tagging = post
        .related(PlPostCounted::taggings)
        .order_by(PlTagging::id.asc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    post.assoc(PlPostCounted::taggings)
        .delete(&tagging, &tx)
        .await
        .unwrap();
    let after = PlPostCounted::find(WELCOME, &tx)
        .await
        .unwrap()
        .tags_count
        .unwrap_or(0);
    check("L1452", &(i64::from(after) - i64::from(before)));
}

#[tokio::test]
async fn associations__has_many_associations__test_depends_and_nullify_on_polymorphic_assoc() {
    let cx = Cx::new(&["authors", "author_addresses", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let author = PlPerson::new()
        .first_name("Laertis")
        .create(&tx)
        .await
        .unwrap();
    let comment = PlComment::filter(PlComment::post_id.eq(Id::<PlPost>::new(WELCOME)))
        .order_by(PlComment::id.asc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let comment = comment
        .change()
        .author(author.id)
        .update(&tx)
        .await
        .unwrap();
    let plain = PlCommentPlain::find(comment.id.into_inner(), &tx)
        .await
        .unwrap();
    check("L1974", &plain.author_id);
    check("L1975", &plain.author_type);
    author.delete(&tx).await.unwrap();
    let plain = PlCommentPlain::find(comment.id.into_inner(), &tx)
        .await
        .unwrap();
    check("L1980", &plain.author_id);
    check("L1981", &plain.author_type);
}
