//! Unit PL (D207): `Preloader` over rows already in hand with `available` target rows, rows of two
//! models loaded together, and an optional polymorphic `belongs_to`.
//!
//! `Preloader.new(records:, associations:, available_records:)` is `Preloader::on(rows)
//! .with(Relation.available(pool))`: the pool is per relation (guide §109). Rails' object identity
//! (`assert_same`) is the value of the loaded row, and `loaded?` is what the loaded row
//! (`post::With<..>`) carries, read without a statement; a plain row has no such accessor. An `assert_no_queries` block that holds the
//! preload is the statements the preload sent; one that reads loaded accessors holds no value of
//! ours (D178).
use loco_orm_conformance::ar::assoc::j1::{Post, Tagging};
use loco_orm_conformance::ar::pl::*;
use loco_orm_conformance::oracle::unchecked;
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
const BOB: i64 = 3;
const MISC_BY_BOB: i64 = 8;
const MISC_BY_MARY: i64 = 9;

/// A post and its author, by key.
async fn post(id: i64, tx: &impl Primary) -> PlPost {
    PlPost::find(id).on(tx).await.unwrap()
}

async fn author(id: i64, tx: &impl Primary) -> PlAuthor {
    PlAuthor::find(id).on(tx).await.unwrap()
}

#[tokio::test]
async fn associations__test_preload_groups_queries_with_same_scope() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let book = PlBook::find(1).on(&tx).await.unwrap();
    let welcome = post(WELCOME, &tx).await;
    // One statement reads the authors of a book and of a post.
    let ((books, posts), sql) = Box::pin(capture(async {
        Preloader::on(vec![book])
            .includes(PlBook::author)
            .also(Preloader::on(vec![welcome]).includes(PlPost::author))
            .run()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L888", &sql.statements.len());
    check("L888/1:assert_equal", &sql.statements.len());
    let (authors, reads) =
        capture(async { (books[0].author().is_some(), posts[0].author().is_some()) }).await;
    if authors != (true, true) {
        panic!("L893: the book and the post carry their authors: {authors:?}");
    }
    check("L893", &reads.statements.len());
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
            .includes(PlPost::author.available([david]))
            .run()
            .on(&tx)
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
    let book = PlBook::new().create().on(&tx).await.unwrap();
    // `book.essay = EssaySpecial.create!`: a record of the subclass, which `book.essay` takes as an `Essay`.
    let essay_special = PlEssaySpecial::new().create().on(&tx).await.unwrap();
    let essay_special = PlEssay::find(*essay_special.id.get())
        .on(&tx)
        .await
        .unwrap();
    let essay_special = book
        .assoc(PlBook::essay)
        .set(&essay_special)
        .on(&tx)
        .await
        .unwrap();
    let book = PlBook::find(book.id).on(&tx).await.unwrap();
    unchecked(
        "L1307",
        &["refute_predicate"],
        "a plain row has no accessor for the association, loaded or not: what is loaded is in its type",
    );
    let (loaded, sql) = capture(async {
        Preloader::on(vec![book])
            .includes(PlBook::essay.available([essay_special.clone()]))
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1309", &sql.statements.len());
    check("L1309/1:assert_equal", &sql.statements.len());
    let (essay, reads) = capture(async { loaded[0].essay().cloned() }).await;
    check("L1313", &reads.statements.is_empty());
    check("L1314", &essay);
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
            .includes(PlPost::author.available([bob]))
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1323", &sql.statements.len());
    check("L1323/1:assert_equal", &sql.statements.len());
    let ((bob, mary), reads) =
        capture(async { (loaded[0].author().cloned(), loaded[1].author().cloned()) }).await;
    check("L1327", &reads.statements.len());
    check("L1327/0:assert_same", &bob);
    check("L1327/2:assert_equal", &mary);
}

#[tokio::test]
async fn associations__test_preload_with_available_records_with_multiple_classes() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let essay = PlEssay::filter(PlEssay::name.eq("A Modest Proposal"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let general = PlCategory::find(1).on(&tx).await.unwrap();
    let david = author(DAVID, &tx).await;
    // A pool holds rows of two classes: one `available` per relation.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![essay])
            .includes(PlEssay::category.available([general]))
            .includes(PlEssay::author.available([david]))
            .run()
            .on(&tx)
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
    // The row in the pool differs from the stored one, so the row that was read can be told from it.
    let mut david = author(DAVID, &tx).await;
    david.name = "not read".to_owned();
    // A scope on the preload reads the author: the pool is not used.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![welcome])
            .includes(
                PlPost::author
                    .filter(PlAuthor::name.eq("David"))
                    .available([david]),
            )
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1403", &sql.statements.len());
    check("L1403/1:assert_equal", &sql.statements.len());
    let (read, reads) = capture(async { loaded[0].author().cloned() }).await;
    check("L1407", &reads.statements.is_empty());
    // `assert_not_equal david.object_id, post.author.object_id`
    check_held("L1408", &["refute_equal"], read.unwrap().name == "David");
}

#[tokio::test]
async fn associations__test_preload_with_available_records_queries_when_collection() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = post(WELCOME, &tx).await;
    // A `has_many` has no pool (`PlPost::comments.available(..)` does not compile): it is read.
    let (loaded, sql) = capture(async {
        Preloader::on(vec![welcome])
            .includes(PlPost::comments)
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1415", &sql.statements.len());
    check("L1415/1:assert_equal", &sql.statements.len());
    let (comments, reads) = capture(async { loaded[0].comments().to_vec() }).await;
    check("L1419", &reads.statements.is_empty());
    // `assert_empty post.comments.to_a - Comment.all`
    let all = PlComment::query().all().on(&tx).await.unwrap();
    let left: Vec<_> = comments.iter().filter(|c| !all.contains(c)).collect();
    check_held(
        "L1420",
        &["assert_empty"],
        left.is_empty() && comments.len() == 2,
    );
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
            .includes(PlPost::author.available([bob]))
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1428", &sql.statements.len());
    check("L1428/1:assert_equal", &sql.statements.len());
    let (david, reads) = capture(async { loaded[0].author().cloned() }).await;
    check("L1432", &reads.statements.len());
    check("L1432/2:assert_equal", &david);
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
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    check(
        "L200",
        &welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let first = welcome
        .related(Post::taggings)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let stored = Tagging::find(first.id.into_inner()).on(&tx).await.unwrap();
    stored
        .change()
        .set(Tagging::taggable_type, "PostWithHasManyNullify".to_string())
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    let post = PlPostMany::find(WELCOME).on(&tx).await.unwrap();
    post.destroy().on(&tx).await.unwrap();
    // The taggings stay, with no reference.
    check("L206", &Tagging::query().count().on(&tx).await.unwrap());
    check(
        "L207",
        &welcome
            .related(Post::taggings)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__join_model__test_delete_polymorphic_has_one_with_nullify() {
    let cx = Cx::new(JOIN_FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(WELCOME).on(&tx).await.unwrap();
    let tagging = welcome
        .related(Post::tagging)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L223", &tagging.clone().map(crate::common::model_of));
    let stored = Tagging::find(tagging.unwrap().id.into_inner())
        .on(&tx)
        .await
        .unwrap();
    stored
        .change()
        .set(Tagging::taggable_type, "PostWithHasOneNullify".to_string())
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    let post = PlPostOne::find(WELCOME).on(&tx).await.unwrap();
    post.destroy().on(&tx).await.unwrap();
    check("L229", &Tagging::query().count().on(&tx).await.unwrap());
    check(
        "L231",
        &welcome
            .related(Post::tagging)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(crate::common::model_of),
    );
}

/// `EagerAssociationTest`'s fixtures that the sponsor rows read (`eager_test.rb:52`).
const EAGER_FIXTURES: &[&str] = &["sponsors", "members", "clubs", "memberships"];

/// `sponsors(:moustache_club_sponsor_for_groucho)`.
async fn groucho_sponsor(tx: &impl Primary) -> PlSponsor {
    PlSponsor::filter(PlSponsor::sponsorable.eq(PlSponsorable::PlMember(Id::new(1))))
        .first()
        .on(tx)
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
        .set(PlSponsor::sponsorable, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let (found, sql) = Box::pin(capture(async {
        PlSponsor::query()
            .includes(PlSponsor::sponsorable)
            .find(sponsor.id)
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L358", &sql.statements.len());
    check("L358/1:assert_equal", &sql.statements.len());
    let (sponsorable, sql) =
        capture(async { found.sponsorable().map(|record| format!("{record:?}")) }).await;
    check("L359/0:assert_nil", &sponsorable);
    check("L359/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__eager__test_finding_with_includes_on_empty_polymorphic_type_column() {
    let cx = Cx::new(EAGER_FIXTURES).await;
    let tx = cx.tx().await;
    let sponsor = groucho_sponsor(&tx).await;
    // `sponsor.update!(sponsorable_type: "", sponsorable_id: nil)`: the two columns as they are.
    PlSponsorRaw::find(sponsor.id.into_inner())
        .on(&tx)
        .await
        .unwrap()
        .change()
        .set(PlSponsorRaw::sponsorable_type, String::new())
        .set(PlSponsorRaw::sponsorable_id, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let (found, sql) = Box::pin(capture(async {
        PlSponsor::query()
            .includes(PlSponsor::sponsorable)
            .find(sponsor.id)
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L367", &sql.statements.len());
    check("L367/2:assert_equal", &sql.statements.len());
    let (sponsorable, sql) =
        capture(async { found.sponsorable().map(|record| format!("{record:?}")) }).await;
    check("L370/0:assert_nil", &sponsorable);
    check("L370/3:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__belongs_to_associations__test_where_on_polymorphic_association_with_nil() {
    let cx = Cx::new(&["comments", "posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    // `Comment.where(author: nil).first` and `where(author: [nil])`: no reference.
    let none = PlComment::filter(PlComment::author.none())
        .order(PlComment::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L66", &none);
    let array = PlComment::filter(PlComment::author.any_of([None::<PlCommentAuthor>]))
        .order(PlComment::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L67", &array);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_polymorphic_with_custom_name_counter_cache() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let car = PlCarPoly::new().create().on(&tx).await.unwrap();
    let wheel = PlWheel::new()
        .set(PlWheel::wheelable, car.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1452",
        &PlCarPoly::find(car.id).on(&tx).await.unwrap().wheels_count,
    );
    wheel
        .change()
        .set(PlWheel::wheelable, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1456",
        &PlCarPoly::find(car.id).on(&tx).await.unwrap().wheels_count,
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
    let post = PlPostCounted::find(WELCOME).on(&tx).await.unwrap();
    let before = post.tags_count;
    let tagging = post
        .related(PlPostCounted::taggings)
        .order(PlTagging::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    post.assoc(PlPostCounted::taggings)
        .delete(&tagging)
        .on(&tx)
        .await
        .unwrap();
    let after = PlPostCounted::find(WELCOME)
        .on(&tx)
        .await
        .unwrap()
        .tags_count;
    // `assert_difference "post.reload.tags_count", -1`: the column is nullable, so the difference is too.
    check("L1452", &before.zip(after).map(|(was, now)| now - was));
}

#[tokio::test]
async fn associations__has_many_associations__test_depends_and_nullify_on_polymorphic_assoc() {
    let cx = Cx::new(&["authors", "author_addresses", "posts", "comments"]).await;
    let tx = cx.tx().await;
    let author = PlPerson::new()
        .set(PlPerson::first_name, "Laertis")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = PlComment::filter(PlComment::post_id.eq(Id::<PlPost>::new(WELCOME)))
        .order(PlComment::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let comment = comment
        .change()
        .set(PlComment::author, author.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let attribute = |comment: &PlComment, name: &str| {
        loco_orm_conformance::ser::record(comment)["attributes"][name].clone()
    };
    check("L1974#0", &attribute(&comment, "author_id"));
    check("L1974#0", &author.id);
    check("L1975", &attribute(&comment, "author_type"));
    author.destroy().on(&tx).await.unwrap();
    let comment = comment.reload().on(&tx).await.unwrap();
    check("L1980", &attribute(&comment, "author_id"));
    check("L1981", &attribute(&comment, "author_type"));
}
