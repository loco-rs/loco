//! `associations_test.rb` remainder (unit AS, D204): the `PreloaderTest` rows that were not
//! ported or stubbed before. The preloader rows that group statements across record classes, take
//! an `available_records` pool, or read a composite key are gaps with the slug each needs.
use crate::common::gap;
use loco_orm_conformance::ar::as_::{Author, PublishedAuthor, PublishedBook};
use loco_orm_conformance::ar::assoc::a6::MComment;
use loco_orm_conformance::prelude::*;

/// `PreloaderTest`'s fixtures (`associations_test.rb:827`) that the ported rows read.
const PRELOAD_FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "books",
    "authors",
    "author_addresses",
    "tags",
    "taggings",
];

#[tokio::test]
async fn associations__test_preload_through() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let comments = MComment::query()
        .filter(MComment::id.in_list([Id::new(6), Id::new(7)]))
        .order_by(MComment::id.asc())
        .all(&tx)
        .await
        .unwrap();
    // `Preloader.new(records: comments, associations: [:author, :post]).call`: the `author`
    // through and the `post` read are two statements; the `assert_no_queries` accessors that
    // follow are loaded reads, sync by type (D178).
    let (_, sql) = capture(async {
        MComment::query()
            .with(MComment::author)
            .with(MComment::ordinary_post)
            .preload(comments, &tx)
            .await
            .unwrap()
    })
    .await;
    check("L1092", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_group_with_klass() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let published_author = PublishedAuthor::new()
        .name("PublishedAuthor")
        .create(&tx)
        .await
        .unwrap();
    PublishedBook::new()
        .name("PublishedBook")
        .author_id(*published_author.id.get())
        .isbn("12345")
        .create(&tx)
        .await
        .unwrap();
    let author = Author::new()
        .name("Author")
        .published_author_id(published_author.id)
        .create(&tx)
        .await
        .unwrap();
    loco_orm_conformance::ar::as_::Book::new()
        .name("Book")
        .author_id(*author.id.get())
        .isbn("67890")
        .create(&tx)
        .await
        .unwrap();
    // `Author.includes(books: [], published_author: { books: [] }).last`
    let result = Author::query()
        .with(Author::books)
        .with(Author::published_author.with(PublishedAuthor::books))
        .last(&tx)
        .await
        .unwrap()
        .unwrap();
    let classes: Vec<serde_json::Value> = result
        .published_author()
        .unwrap()
        .books()
        .iter()
        .map(|_| serde_json::json!({ "__class": PublishedBook::NAME }))
        .collect();
    check("L1637", &classes);
}

#[tokio::test]
async fn associations__test_preload_can_group_multi_level_ping_pong_through() {
    // Rails reads `[mary]` with `similar_posts: :comments` and `favorite_authors` nested in 9
    // statements (8 with automatic scope inversing): one statement per relation per level here,
    // with no cross-class grouping or inverse-scope sharing to fix those counts.
    if gap("preload-grouped-statements") {
        return;
    }
    unreachable!("known gap: preload-grouped-statements");
}

#[tokio::test]
async fn associations__test_preload_does_not_group_same_class_different_scope() {
    // `Preloader.new(records: [post, postesque], ..)` preloads two record classes at once and
    // counts 2 statements (3 with the nested address): `Query::preload` takes one model's rows.
    if gap("preload-grouped-statements") {
        return;
    }
    unreachable!("known gap: preload-grouped-statements");
}

#[tokio::test]
async fn associations__test_preload_does_not_group_same_scope_different_key_name() {
    // `records: [post, postesque]` with `associations: :author` (a `primary_key: :name` link on
    // one class): a mixed-class preload, counted as 2 statements.
    if gap("preload-grouped-statements") {
        return;
    }
    unreachable!("known gap: preload-grouped-statements");
}

#[tokio::test]
async fn associations__test_preload_wont_set_the_wrong_target() {
    // `Preloader.new(.., available_records: [[some_other_record]])`: no `available_records` pool.
    if gap("preload-available-records") {
        return;
    }
    unreachable!("known gap: preload-available-records");
}

#[tokio::test]
async fn associations__test_preload_has_many_association_with_composite_foreign_key() {
    // `Cpk::Order` / `Cpk::Book` have composite keys; `Keyed` is a single-column key.
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_preload_belongs_to_association_with_composite_foreign_key() {
    // `Cpk::Book belongs_to :order` over a two-column foreign key.
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_preload_has_many_through_association_with_composite_query_constraints()
{
    // `Sharded::BlogPost` through `Sharded::Tag` with two-column `query_constraints`.
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_preloads_has_many_on_model_with_a_composite_primary_key_through_id_attribute(
) {
    // `Cpk::Order` has a composite primary key.
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}

#[tokio::test]
async fn associations__test_preloads_belongs_to_a_composite_primary_key_model_through_id_attribute()
{
    // `Cpk::Order` has a composite primary key.
    if gap("persistence-composite-key") {
        return;
    }
    unreachable!("known gap: persistence-composite-key");
}
