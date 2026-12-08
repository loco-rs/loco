//! Unit KQ (D251): composite-key rows that need a key component that may be NULL
//! (`Option<T>` in `key = (..)`) or an address that is not the key (`query_constraints`).
//!
//! `Sharded::Comment` is addressed by `query_constraints :blog_id, :id` while its primary key is
//! `id`: `KqComment` declares exactly that, so a comment off its post (`blog_id` NULL) is still the
//! row `blog_id IS NULL AND id = ?`. `Cpk::Order` is keyed `[:shop_id, :id]` and Rails creates it
//! with a NULL `shop_id`: `KqOrder`'s first key component is `Option<i32>`.
use loco_orm_conformance::ar::cr::{CrOrder, CrOrderAgreement, ShBlogPost, ShBlogPostTag, ShComment, ShTag};
use loco_orm_conformance::ar::kq::{
    KqBlogPost, KqBlogPostWithRevision, KqBook, KqComment, KqCpkTag, KqNonCpkBook, KqNonCpkOrder, KqNullifyingOrder,
    KqOrder,
};
use crate::common::relation;
use loco_orm_conformance::prelude::*;

/// `fixtures :sharded_blogs, :sharded_blog_posts, :sharded_comments, ..` (`associations_test.rb:47`).
const SHARDED: &[&str] = &["sharded_blogs", "sharded_blog_posts", "sharded_comments"];

const GREAT_POST_BLOG: i32 = 969_142_904;
const GREAT_POST: i64 = 357_271_355;
const GREAT_COMMENT: i64 = 798_232_039;

/// `Sharded::Comment.where(blog_id:, blog_post_id:)`, ordered by `id` (Rails sorts by it).
async fn comments_of(post: &KqBlogPost, tx: &Transaction<'_>) -> Vec<KqComment> {
    KqComment::query()
        .filter(KqComment::blog_id.eq(post.blog_id))
        .filter(KqComment::blog_post_id.eq(post.id))
        .order_by(KqComment::id)
        .all(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn associations__test_has_many_association_from_a_model_with_query_constraints_different_from_the_association(
) {
    let cx = Cx::new(SHARDED).await;
    let tx = cx.tx().await;
    // `Sharded::BlogPostWithRevision.find(blog_post.id)`: the row's address is three columns.
    let blog_post = KqBlogPostWithRevision::query()
        .filter(KqBlogPostWithRevision::id.eq(GREAT_POST))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let (comments, sql) = capture(async {
        blog_post
            .related(KqBlogPostWithRevision::comments)
            .order_by(KqComment::id)
            .all(&tx)
            .await
            .unwrap()
    })
    .await;
    check_match(
        "L263",
        sql.statements.first().unwrap(),
        r#"WHERE .*"sharded_comments"\."blog_id" ="#,
    );
    check_unordered("L264", &comments);
    check("L265", &comments);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_association_with_query_constraints_assigns_id_on_replacement(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Cpk::NonCpkBook.create!(id: 1, author_id: 2, non_cpk_order: Cpk::NonCpkOrder.new)`
    let order = KqNonCpkOrder::new().create(&tx).await.unwrap();
    let book = KqNonCpkBook::new()
        .author_id(2)
        .id(1)
        .order_id(Some(order.id))
        .create(&tx)
        .await
        .unwrap();
    let other_order = KqNonCpkOrder::new().create(&tx).await.unwrap();
    // `book.non_cpk_order = other_order`
    let book = book
        .assoc(KqNonCpkBook::non_cpk_order)
        .set(&other_order, &tx)
        .await
        .unwrap();
    check("L1917", &book.order_id);
}

/// `comment = sharded_comments(:great_comment_blog_post_one)`: addressed by `id` alone, as Rails' `find`.
async fn great_comment(tx: &Transaction<'_>) -> KqComment {
    KqComment::find(Id::new(GREAT_COMMENT), tx).await.unwrap()
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association() {
    let cx = Cx::new(SHARDED).await;
    let tx = cx.tx().await;
    let blog_post = KqBlogPost::find((GREAT_POST_BLOG, GREAT_POST), &tx).await.unwrap();
    // `Sharded::Comment.new(body: ..).save`: `blog_id` is NULL.
    let comment = KqComment::new().body("Great post! :clap:").create(&tx).await.unwrap();
    // `blog_post.comments << comment`
    let comment = blog_post
        .assoc(KqBlogPost::comments)
        .push(&comment, &tx)
        .await
        .unwrap();
    let (_, sql) = capture(async { blog_post.related(KqBlogPost::comments).all(&tx).await.unwrap() }).await;
    check_relation_sql("L324", &sql);
    check("L325", &comment.blog_post_id);
    check("L326", &comment.blog_id);
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_has_many_association() {
    let cx = Cx::new(SHARDED).await;
    let tx = cx.tx().await;
    let blog_post = KqBlogPost::find((GREAT_POST_BLOG, GREAT_POST), &tx).await.unwrap();
    let comment = great_comment(&tx).await;
    // `assert_not_empty(blog_post.comments)`
    let (_, sql) = capture(async { blog_post.related(KqBlogPost::comments).all(&tx).await.unwrap() }).await;
    check_relation_sql("L333", &sql);
    // `blog_post.comments = []`
    blog_post
        .assoc(KqBlogPost::comments)
        .replace(&[], &tx)
        .await
        .unwrap();
    let comment = KqComment::find(comment.id, &tx).await.unwrap();
    check("L337", &comment.blog_post_id);
    check("L338", &comment.blog_id);
    // `assert_empty(blog_post.comments)`, then `assert_empty(blog_post.reload.comments)`
    let loaded = comments_of(&blog_post, &tx).await;
    check("L340", &relation("Sharded::Comment", &Ok(loaded)));
    let blog_post = blog_post.reload(&tx).await.unwrap();
    let (_, sql) = capture(async { blog_post.related(KqBlogPost::comments).all(&tx).await.unwrap() }).await;
    check_relation_sql("L341", &sql);
}

#[tokio::test]
async fn associations__test_nullify_composite_foreign_key_belongs_to_association() {
    let cx = Cx::new(SHARDED).await;
    let tx = cx.tx().await;
    let comment = great_comment(&tx).await;
    // `assert_not_nil(comment.blog_post)`
    let post = comment.related(KqComment::blog_post).first(&tx).await.unwrap();
    check("L361", &post);
    // `comment.blog_post = nil` then `comment.save`
    let comment = comment
        .assoc(KqComment::blog_post)
        .clear(&tx)
        .await
        .unwrap();
    check("L364", &comment.blog_id);
    check("L365", &comment.blog_post_id);
    let post = comment.related(KqComment::blog_post).first(&tx).await.unwrap();
    check("L368", &post);
    let comment = comment.reload(&tx).await.unwrap();
    let post = comment.related(KqComment::blog_post).first(&tx).await.unwrap();
    check("L369", &post);
}

#[tokio::test]
async fn associations__has_one_associations__test_nullification_on_cpk_association() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Cpk::Book.create!(id: [1, 2])`, `Cpk::Book.create!(id: [3, 4])`
    let book = KqBook::new().author_id(1).id(2).create(&tx).await.unwrap();
    let other_book = KqBook::new().author_id(3).id(4).create(&tx).await.unwrap();
    // `Cpk::OrderWithNullifiedBook.create!(book: book)`: the order's `shop_id` is NULL.
    let order = KqNullifyingOrder::new().create(&tx).await.unwrap();
    order
        .assoc(KqNullifyingOrder::book)
        .set(&book, &tx)
        .await
        .unwrap();
    // `order.book = other_book` nullifies the book it replaces.
    order
        .assoc(KqNullifyingOrder::book)
        .set(&other_book, &tx)
        .await
        .unwrap();
    let book = book.reload(&tx).await.unwrap();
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
    let cpk_book = KqBook::find(FIRST_BOOK, &tx).await.unwrap();
    // `order = cpk_book.build_order; cpk_book.save`: the order is created with a NULL `shop_id`.
    let (cpk_book, _order) = cpk_book
        .assoc(KqBook::order)
        .create(KqOrder::new(), &tx)
        .await
        .unwrap();
    check("L375", &cpk_book.order_id);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_belongs_to_with_explicit_composite_primary_key(
) {
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    let cpk_book = KqBook::find(FIRST_BOOK, &tx).await.unwrap();
    // `order = cpk_book.build_order_explicit_fk_pk; order.shop_id = 123; cpk_book.save`
    let (cpk_book, _order) = cpk_book
        .assoc(KqBook::order_explicit_fk_pk)
        .create(KqOrder::new().shop_id(Some(123)), &tx)
        .await
        .unwrap();
    check("L385", &cpk_book.order_id);
    check("L386", &cpk_book.shop_id);
    let cpk_book = cpk_book.reload(&tx).await.unwrap();
    let found = cpk_book
        .related(KqBook::order_explicit_fk_pk)
        .first(&tx)
        .await
        .unwrap();
    check("L387", &found);
}

#[tokio::test]
async fn associations__belongs_to_associations__test_should_reload_association_on_model_with_query_constraints_when_foreign_key_changes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let blog = loco_orm_conformance::schema::s::ShardedBlog::new()
        .create(&tx)
        .await
        .unwrap();
    let blog_id = i32::try_from(*blog.id.get()).unwrap();
    let blog_post = KqBlogPost::new().blog_id(blog_id).create(&tx).await.unwrap();
    let comment = KqComment::new().blog_id(Some(blog_id)).create(&tx).await.unwrap();
    // Rails reads `comment.blog_post` once (no post yet) and then sets the key; a read here is a
    // statement, never a cached value, so only the read after the key changed is the row.
    let comment = comment
        .change()
        .blog_post_id(Some(blog_post.id))
        .update(&tx)
        .await
        .unwrap();
    let after = comment.related(KqComment::blog_post).first(&tx).await.unwrap();
    check("L434", &after);
}

#[tokio::test]
async fn associations__test_preload_has_many_association_with_composite_foreign_key() {
    let cx = Cx::new(SHARDED).await;
    let tx = cx.tx().await;
    let posts = ShBlogPost::query()
        .filter(ShBlogPost::id.in_list([GREAT_POST, 1_055_755_181]))
        .order_by(ShBlogPost::id)
        .all(&tx)
        .await
        .unwrap();
    // `Preloader.new(records: blog_posts, associations: [:comments]).call`
    let loaded = ShBlogPost::query()
        .with(ShBlogPost::comments.order_by(ShComment::id))
        .preload(posts, &tx)
        .await
        .unwrap();
    let mut every_post_loaded = true;
    for post in &loaded {
        let read = post
            .related(ShBlogPost::comments)
            .order_by(ShComment::id)
            .all(&tx)
            .await
            .unwrap();
        every_post_loaded &= post.comments() == read.as_slice();
    }
    check("L1489", &every_post_loaded);
    let post = loaded.iter().find(|post| post.id == GREAT_POST).unwrap();
    check("L1490", &post.comments().to_vec());
}

#[tokio::test]
async fn associations__test_preload_belongs_to_association_with_composite_foreign_key() {
    let cx = Cx::new(SHARDED).await;
    let tx = cx.tx().await;
    let comments = ShComment::query()
        .filter(ShComment::id.in_list([GREAT_COMMENT, 70_386_037]))
        .order_by(ShComment::id)
        .all(&tx)
        .await
        .unwrap();
    // `Preloader.new(records: comments, associations: :blog_post).call`
    let loaded = ShComment::query()
        .with(ShComment::blog_post)
        .preload(comments, &tx)
        .await
        .unwrap();
    let mut every_comment_loaded = true;
    for comment in &loaded {
        let read = comment.related(ShComment::blog_post).first(&tx).await.unwrap();
        every_comment_loaded &= comment.blog_post() == read.as_ref();
    }
    check("L1499", &every_comment_loaded);
    let comment = loaded.iter().find(|comment| comment.id == GREAT_COMMENT).unwrap();
    check("L1500", &comment.blog_post());
}

#[tokio::test]
async fn associations__test_preload_has_many_through_association_with_composite_query_constraints() {
    let cx = Cx::new(&[
        "sharded_blog_posts",
        "sharded_tags",
        "sharded_blog_posts_tags",
    ])
    .await;
    let tx = cx.tx().await;
    let short_read = ShTag::find((GREAT_POST_BLOG, 903_601_338), &tx).await.unwrap();
    let breaking_news = ShTag::find((308_674_288, 684_946_826), &tx).await.unwrap();
    // `Preloader.new(records: tags, associations: :blog_posts).call`
    let loaded = ShTag::query()
        .with(ShTag::blog_posts)
        .preload(vec![short_read.clone(), breaking_news], &tx)
        .await
        .unwrap();
    let mut every_tag_loaded = true;
    for tag in &loaded {
        let read = tag
            .related(ShTag::blog_posts)
            .order_by(ShBlogPost::id)
            .all(&tx)
            .await
            .unwrap();
        let mut held = tag.blog_posts().to_vec();
        held.sort_by_key(|post| post.id);
        every_tag_loaded &= held == read;
    }
    check("L1519", &every_tag_loaded);
    let expected_blog_post_ids = ShBlogPostTag::query()
        .filter(ShBlogPostTag::blog_id.eq(short_read.blog_id))
        .filter(ShBlogPostTag::tag_id.eq(short_read.id))
        .select(ShBlogPostTag::blog_post_id)
        .all(&tx)
        .await
        .unwrap();
    check("L1525", &expected_blog_post_ids);
    let tag = loaded.iter().find(|tag| tag.id == 903_601_338).unwrap();
    let mut ids: Vec<i64> = tag.blog_posts().iter().map(|post| post.id).collect();
    ids.sort_unstable();
    check("L1527", &ids);
}

/// `cpk_orders(:cpk_groceries_order_2)`: `(shop_id, id)`.
const GROCERIES_ORDER_2: (i32, i64) = (594_381_122, 115_020_421);

#[tokio::test]
async fn associations__test_preloads_has_many_on_model_with_a_composite_primary_key_through_id_attribute(
) {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::find(GROCERIES_ORDER_2, &tx).await.unwrap();
    let order_agreements = CrOrderAgreement::query()
        .filter(CrOrderAgreement::order_id.eq(order.id))
        .order_by(CrOrderAgreement::id)
        .all(&tx)
        .await
        .unwrap();
    check("L1535", &order_agreements);
    let held = order
        .related(CrOrder::order_agreements)
        .order_by(CrOrderAgreement::id)
        .all(&tx)
        .await
        .unwrap();
    check("L1536", &held);
    let (loaded, sql) = capture(async {
        CrOrder::query()
            .filter(CrOrder::id.eq(order.id))
            .with(CrOrder::order_agreements)
            .all(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1543", &sql.statements.len());
    check_match(
        "L1549",
        sql.statements.last().unwrap(),
        r#"SELECT.*WHERE.* "cpk_order_agreements"\."order_id" = (\?|(\d+)|\$\d)$"#,
    );
    check("L1550", &loaded[0].order_agreements().to_vec());
}

#[tokio::test]
async fn associations__test_preloads_belongs_to_a_composite_primary_key_model_through_id_attribute(
) {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order_agreement = CrOrderAgreement::find(Id::new(390_138_791), &tx).await.unwrap();
    let found = order_agreement
        .related(CrOrderAgreement::order)
        .first(&tx)
        .await
        .unwrap();
    check("L1556", &found);
    let (loaded, sql) = capture(async {
        CrOrderAgreement::query()
            .filter(CrOrderAgreement::id.eq(order_agreement.id))
            .with(CrOrderAgreement::order)
            .all(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1563", &sql.statements.len());
    check_match(
        "L1569",
        sql.statements.last().unwrap(),
        r#"SELECT.*WHERE.* "cpk_orders"\."id" = (\?|(\d+)|\$\d)$"#,
    );
    check("L1570", &loaded[0].order());
}

#[tokio::test]
async fn associations__has_many_through_associations__test_destroy_all_on_composite_primary_key_model() {
    let cx = Cx::new(&["cpk_orders", "cpk_tags", "cpk_order_tags"]).await;
    let tx = cx.tx().await;
    let tag = KqCpkTag::query()
        .filter(KqCpkTag::name.eq("Loyal customer"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let orders = tag
        .related(KqCpkTag::orders)
        .order_by(CrOrder::id)
        .all(&tx)
        .await
        .unwrap();
    check("L456", &orders);
    // `tag.orders.destroy_all`: the join rows go, the orders stay.
    tag.assoc(KqCpkTag::orders).clear(&tx).await.unwrap();
    let held = tag.related(KqCpkTag::orders).all(&tx).await;
    check("L459", &relation("Cpk::Order", &held));
    let reloaded = tag.related(KqCpkTag::orders).all(&tx).await;
    check("L460", &relation("Cpk::Order", &reloaded));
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
        .order_by(ShBlogPost::id)
        .with(ShBlogPost::tags)
        .all(&tx)
        .await
        .unwrap();
    let mut every_post_loaded = true;
    for post in &blog_posts {
        let read = post
            .related(ShBlogPost::tags)
            .order_by(ShTag::id)
            .all(&tx)
            .await
            .unwrap();
        let mut held = post.tags().to_vec();
        held.sort_by_key(|tag| tag.id);
        every_post_loaded &= held == read;
    }
    check("L1701", &every_post_loaded);
    let expected_tag_ids = ShBlogPostTag::query()
        .filter(ShBlogPostTag::blog_id.eq(GREAT_POST_BLOG))
        .filter(ShBlogPostTag::blog_post_id.eq(GREAT_POST))
        .select(ShBlogPostTag::tag_id)
        .all(&tx)
        .await
        .unwrap();
    check_unordered("L1708", &expected_tag_ids);
    let blog_post = blog_posts.iter().find(|post| post.id == GREAT_POST).unwrap();
    let mut ids: Vec<i64> = blog_post.tags().iter().map(|tag| tag.id).collect();
    ids.sort_unstable();
    check("L1712", &ids);
}

#[tokio::test]
async fn associations__test_append_composite_foreign_key_has_many_association_with_autosave() {
    let cx = Cx::new(SHARDED).await;
    let tx = cx.tx().await;
    let blog_post = KqBlogPost::find((GREAT_POST_BLOG, GREAT_POST), &tx).await.unwrap();
    // `blog_post.comments << Sharded::Comment.new(body: ..)`: the unsaved comment is saved with its link.
    let comment = blog_post
        .assoc(KqBlogPost::comments)
        .create(KqComment::new().body("Great post! :clap:"), &tx)
        .await
        .unwrap();
    let persisted = KqComment::query()
        .filter(KqComment::id.eq(comment.id))
        .exists(&tx)
        .await
        .unwrap();
    check("L435", &persisted);
    let (_, sql) = capture(async { blog_post.related(KqBlogPost::comments).all(&tx).await.unwrap() }).await;
    check_relation_sql("L436", &sql);
    check("L437", &comment.blog_post_id);
    check("L438", &comment.blog_id);
}
