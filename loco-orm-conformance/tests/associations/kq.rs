//! Unit KQ (D251): composite-key rows that need a key component that may be NULL
//! (`Option<T>` in `key = (..)`) or an address that is not the key (`query_constraints`).
//!
//! `Sharded::Comment` is addressed by `query_constraints :blog_id, :id` while its primary key is
//! `id`: `KqComment` declares exactly that, so a comment off its post (`blog_id` NULL) is still the
//! row `blog_id IS NULL AND id = ?`. `Cpk::Order` is keyed `[:shop_id, :id]` and Rails creates it
//! with a NULL `shop_id`: `KqOrder`'s first key component is `Option<i32>`.
use loco_orm_conformance::ar::cr::{
    CrBook, CrChapter, CrOrder, CrOrderAgreement, ShBlogPost, ShBlogPostTag,
};
use loco_orm_conformance::ar::kq::{
    KqBlogPostWithRevision, KqBook, KqBookWithOrderAgreements, KqComment, KqNonCpkBook,
    KqNonCpkOrder, KqNullifyingOrder, KqOrder,
};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// Why `new_record?` of an unsaved order is not asked.
const SHAPE: &str = "a create shape is another type than a stored row, so it is always new";

/// `fixtures :sharded_blogs, :sharded_blog_posts, :sharded_comments, ..` (`associations_test.rb:47`).
const SHARDED: &[&str] = &["sharded_blogs", "sharded_blog_posts", "sharded_comments"];

const GREAT_POST_BLOG: i32 = 969_142_904;
const GREAT_POST: i64 = 357_271_355;

#[tokio::test]
async fn associations__test_has_many_association_from_a_model_with_query_constraints_different_from_the_association(
) {
    let cx = Cx::new(SHARDED).await;
    let tx = cx.tx().await;
    // `Sharded::BlogPostWithRevision.find(blog_post.id)`: the row's address is three columns.
    let blog_post = KqBlogPostWithRevision::query()
        .filter(KqBlogPostWithRevision::id.eq(GREAT_POST))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (comments, sql) = Box::pin(capture(async {
        blog_post
            .related(KqBlogPostWithRevision::comments)
            .order(KqComment::id)
            .all()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check_match(
        "L263",
        sql.statements.first().unwrap(),
        r#"WHERE .*"sharded_comments"\."blog_id" ="#,
    );
    check_unordered("L264", &comments);
    // `Sharded::Comment.where(blog_id: .., blog_post_id: ..)`
    let expected = KqComment::filter(KqComment::blog_id.eq(blog_post.blog_id))
        .filter(KqComment::blog_post_id.eq(blog_post.id))
        .order(KqComment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L265#0", &expected);
    check("L265#0", &comments);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association_with_query_constraints_assigns_id_on_replacement(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Cpk::NonCpkBook.create!(id: 1, author_id: 2, non_cpk_order: Cpk::NonCpkOrder.new)`
    let book = Graph::create(
        KqNonCpkBook::new()
            .set(KqNonCpkBook::author_id, 2)
            .set(KqNonCpkBook::id, 1),
    )
    .belongs_to(KqNonCpkBook::non_cpk_order, KqNonCpkOrder::new())
    .save()
    .on(&tx)
    .await
    .unwrap();
    let other_order = KqNonCpkOrder::new().create().on(&tx).await.unwrap();
    // `book.non_cpk_order = other_order`: the association finds the column. It writes the book too, which Rails leaves to
    // the next save.
    let book = book
        .assoc(KqNonCpkBook::non_cpk_order)
        .set(&other_order)
        .on(&tx)
        .await
        .unwrap();
    check("L1917#0", &other_order.id);
    check("L1917#0", &book.order_id);
}

#[tokio::test]
async fn associations__has_one_associations__test_nullification_on_cpk_association() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Cpk::Book.create!(id: [1, 2])`, `Cpk::Book.create!(id: [3, 4])`
    let book = KqBook::new()
        .set(KqBook::author_id, 1)
        .set(KqBook::id, 2)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let other_book = KqBook::new()
        .set(KqBook::author_id, 3)
        .set(KqBook::id, 4)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::OrderWithNullifiedBook.create!(book: book)`: the order's `shop_id` is NULL.
    let order = KqNullifyingOrder::new().create().on(&tx).await.unwrap();
    order
        .assoc(KqNullifyingOrder::book)
        .set(&book)
        .on(&tx)
        .await
        .unwrap();
    // `order.book = other_book` nullifies the book it replaces.
    order
        .assoc(KqNullifyingOrder::book)
        .set(&other_book)
        .on(&tx)
        .await
        .unwrap();
    let book = book.reload().on(&tx).await.unwrap();
    check("L182", &book.order_id);
    check("L183", &book.shop_id);
}

/// `cpk_books(:cpk_great_author_first_book)`'s `(author_id, id)`.
const FIRST_BOOK: (i32, i32) = (550_090_038, 342_015_473);

#[tokio::test]
async fn associations__belongs_to_associations__test_building_the_belonging_object_for_composite_primary_key(
) {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    let cpk_book = KqBook::find(FIRST_BOOK).on(&tx).await.unwrap();
    // `order = cpk_book.build_order; cpk_book.save`: the order is created with a NULL `shop_id`.
    let (cpk_book, _order) = cpk_book
        .assoc(KqBook::order)
        .create(KqOrder::new())
        .on(&tx)
        .await
        .unwrap();
    check("L375", &cpk_book.order_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_explicit_composite_primary_key(
) {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    let cpk_book = KqBook::find(FIRST_BOOK).on(&tx).await.unwrap();
    // `order = cpk_book.build_order_explicit_fk_pk; order.shop_id = 123; cpk_book.save`
    let (cpk_book, _order) = cpk_book
        .assoc(KqBook::order_explicit_fk_pk)
        .create(KqOrder::new().set(KqOrder::shop_id, Some(123)))
        .on(&tx)
        .await
        .unwrap();
    check("L385", &cpk_book.order_id);
    check("L386", &cpk_book.shop_id);
    let cpk_book = cpk_book.reload().on(&tx).await.unwrap();
    let found = cpk_book
        .related(KqBook::order_explicit_fk_pk)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L387", &found);
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_for_new_record_owner_with_composite_primary_key_present(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Cpk::Book.create!(id: [1, 10], title: ..)` and its chapter
    let book = CrBook::new()
        .set(CrBook::author_id, Id::new(1))
        .set(CrBook::id, 10)
        .set(CrBook::title, "Some book")
        .create()
        .on(&tx)
        .await
        .unwrap();
    book.assoc(CrBook::chapters)
        .create(
            CrChapter::new()
                .set(CrChapter::id, 100)
                .set(CrChapter::title, "Some chapter"),
        )
        .on(&tx)
        .await
        .unwrap();
    // `new_book = Cpk::Book.new(id: [1, 10])`: the draft reads the chapters by the key it holds.
    // `assert_predicate new_book, :new_record?` holds by type: a draft is not a stored book.
    let held = CrBook::new()
        .set(CrBook::author_id, Id::new(1))
        .set(CrBook::id, 10)
        .related(CrBook::chapters)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L2046", &held);
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_for_new_record_owner_with_composite_primary_key_present(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Cpk::Order.create!(id: [1, 10])`, `order.create_book!(id: [1, 100], title: "Some book")`
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    order
        .assoc(CrOrder::book)
        .create(
            CrBook::new()
                .set(CrBook::author_id, Id::new(1))
                .set(CrBook::id, 100)
                .set(CrBook::title, "Some book"),
        )
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::Order.new(id: [1, 10]).book`
    unchecked("L191", &["assert_predicate"], SHAPE);
    let found = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 10)
        .related(CrOrder::book)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L193", &found);
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_for_new_record_owner_with_composite_primary_key_missing(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .set(CrOrder::id, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    order
        .assoc(CrOrder::book)
        .create(
            CrBook::new()
                .set(CrBook::author_id, Id::new(1))
                .set(CrBook::id, 100)
                .set(CrBook::title, "Some book"),
        )
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::Order.new(shop_id: 1).book`: no `id`, so no row.
    let new_order = CrOrder::new().set(CrOrder::shop_id, 1);
    unchecked("L201", &["assert_predicate"], SHAPE);
    check("L202", &new_order.present(CrOrder::id));
    let found = new_order
        .related(CrOrder::book)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L204", &found);
}

#[tokio::test]
async fn associations__has_many_through_associations__test_loading_cpk_association_with_unpersisted_owner(
) {
    let cx = Cx::new(&["cpk_orders"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::new()
        .set(CrOrder::shop_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::BookWithOrderAgreements.new(id: [1, 2], order: order)`
    let book = KqBookWithOrderAgreements::new()
        .set(KqBookWithOrderAgreements::author_id, 1)
        .set(KqBookWithOrderAgreements::id, 2)
        .set(KqBookWithOrderAgreements::order, &order);
    CrOrderAgreement::new()
        .set(CrOrderAgreement::order_id, Some(order.id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let held = book
        .related(KqBookWithOrderAgreements::order_agreements)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1708", &held);
}

#[tokio::test]
async fn associations__eager__test_preloading_has_many_through_association_associated_by_a_composite_query_constraints(
) {
    let cx = Cx::new(&[
        "sharded_blogs",
        "sharded_blog_posts",
        "sharded_tags",
        "sharded_blog_posts_tags",
    ])
    .await;
    let tx = cx.tx().await;
    // `Sharded::BlogPost.where(blog_id: blog_ids).includes(:tags)`
    let blog_posts = ShBlogPost::query()
        .filter(ShBlogPost::blog_id.in_list([GREAT_POST_BLOG, 308_674_288]))
        .order(ShBlogPost::id)
        .includes(ShBlogPost::tags)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // Every post carries the tags of its own blog: a preload that mixed blogs would show here.
    let every_post_loaded = blog_posts
        .iter()
        .all(|post| post.tags().iter().all(|tag| tag.blog_id == post.blog_id));
    check("L1701", &every_post_loaded);
    let expected_tag_ids = ShBlogPostTag::query()
        .filter(ShBlogPostTag::blog_id.eq(GREAT_POST_BLOG))
        .filter(ShBlogPostTag::blog_post_id.eq(GREAT_POST))
        .select(ShBlogPostTag::tag_id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_unordered("L1708", &expected_tag_ids);
    let blog_post = blog_posts
        .iter()
        .find(|post| post.id == GREAT_POST)
        .unwrap();
    let mut ids: Vec<i64> = blog_post.tags().iter().map(|tag| tag.id).collect();
    ids.sort_unstable();
    check("L1712", &ids);
}
