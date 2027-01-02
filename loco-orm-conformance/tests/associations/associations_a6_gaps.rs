//! Rows of unit A6 (D185) that need a composite primary key or `query_constraints`: the
//! fixtures are `Cpk::Order` / `Cpk::Book` / `Sharded::BlogPost` (two-column keys), and a
//! `#[model]` has exactly one key (known gap `persistence-composite-key`). D206 ports the rows over
//! composite foreign keys; two stay gapped (`query-constraints`, `composite-key-polymorphic`).
use loco_orm_conformance::ar::assoc::ag::{AgShParent, AgShPost};
use loco_orm_conformance::ar::cr::{
    CrCar, CrCarReview, CrOrder, CrOrderAgreement, ShBlogPost, ShComment,
};
use loco_orm_conformance::prelude::*;

/// `sharded_comments(:great_comment_blog_post_one)` and `(:great_comment_blog_post_two)`:
/// `(blog_id, id)`, and the post they belong to.
const GREAT_COMMENT_BLOG: i32 = 969_142_904;
const GREAT_COMMENT: i64 = 798_232_039;
const GREAT_COMMENT_BLOG_TWO: i32 = 308_674_288;
const GREAT_COMMENT_TWO: i64 = 70_386_037;
const GREAT_POST_BLOG: i32 = 969_142_904;
const GREAT_POST: i64 = 357_271_355;
/// `cpk_orders(:cpk_groceries_order_1)`: its `id`.
const GROCERIES_ORDER: i64 = 885_633_525;

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_foreign_key_finds_associated_record()
{
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = ShComment::find((GREAT_COMMENT_BLOG, GREAT_COMMENT))
        .on(&tx)
        .await
        .unwrap();
    let blog_post = comment
        .related(ShComment::blog_post)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L155", &blog_post);
}

#[tokio::test]
async fn associations__test_belongs_to_a_cpk_model_by_id_attribute() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    // `cpk_groceries_order_1`; the agreement names the order by its `id` alone.
    let agreement = CrOrderAgreement::new()
        .set(CrOrderAgreement::order_id, Some(GROCERIES_ORDER))
        .set(CrOrderAgreement::signature, "signed")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = agreement
        .related(CrOrderAgreement::order)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L183", &found);
}

#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_primary_key_uses_composite_pk_in_sql()
{
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = ShComment::find((GREAT_COMMENT_BLOG, GREAT_COMMENT))
        .on(&tx)
        .await
        .unwrap();
    let (_post, sql) = capture(comment.related(ShComment::blog_post).first().on(&tx)).await;
    let first = sql.statements.first().unwrap();
    check_match("L193", first, r#""sharded_blog_posts"\."blog_id" ="#);
    check_match("L194", first, r#""sharded_blog_posts"\."id" ="#);
}

async fn comment(tx: &Transaction<'_>, blog_id: i32, id: i64) -> ShComment {
    ShComment::query()
        .filter(ShComment::blog_id.eq(blog_id))
        .filter(ShComment::id.eq(id))
        .sole()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn associations__test_querying_by_whole_associated_records_using_query_constraints() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    // `where(comments: [c1, c2])`: the keys are read from the records.
    let one = comment(&tx, GREAT_COMMENT_BLOG, GREAT_COMMENT).await;
    let two = comment(&tx, GREAT_COMMENT_BLOG_TWO, GREAT_COMMENT_TWO).await;
    let posts = ShBlogPost::query()
        .filter(ShBlogPost::comments.is(&one).unwrap() | ShBlogPost::comments.is(&two).unwrap())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut ids: Vec<i64> = posts.iter().map(|post| post.id).collect();
    ids.sort_unstable();
    check("L203", &ids);
}

#[tokio::test]
async fn associations__test_querying_by_single_associated_record_works_using_query_constraints() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comment = comment(&tx, GREAT_COMMENT_BLOG_TWO, GREAT_COMMENT_TWO).await;
    let posts = ShBlogPost::query()
        .filter(ShBlogPost::comments.is(&comment).unwrap())
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut ids: Vec<i64> = posts.iter().map(|post| post.id).collect();
    ids.sort_unstable();
    check("L212", &ids);
}

#[tokio::test]
async fn associations__test_querying_by_relation_with_composite_key() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let posts = ShBlogPost::query()
        .filter(ShBlogPost::comments.any(ShComment::body.eq("I really enjoyed the post!")))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut ids: Vec<i64> = posts.iter().map(|post| post.id).collect();
    ids.sort_unstable();
    check("L220", &ids);
}

#[tokio::test]
async fn associations__test_has_many_association_with_composite_foreign_key_loads_records() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let blog_post = ShBlogPost::find((GREAT_POST_BLOG, GREAT_POST))
        .on(&tx)
        .await
        .unwrap();
    let comments = blog_post
        .related(ShBlogPost::comments)
        .order(ShComment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L227", &comments);
    check("L228", &comments);
}

#[tokio::test]
async fn associations__test_belongs_to_with_explicit_composite_foreign_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let car = CrCar::new()
        .set(CrCar::make, "Tesla")
        .set(CrCar::model, "Model S")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let review = Graph::create(
        CrCarReview::new()
            .set(CrCarReview::comment, "Great car!")
            .set(CrCarReview::rating, 5),
    )
    .belongs_to(CrCarReview::car, Graph::of(&car))
    .save()
    .on(&tx)
    .await
    .unwrap();
    let review = review.reload().on(&tx).await.unwrap();
    let (found, sql) = capture(review.related(CrCarReview::car).first().on(&tx)).await;
    check("L238", &found);
    let first = sql.statements.first().unwrap();
    check_match("L241", first, r#""cpk_cars"\."make" ="#);
    check_match("L242", first, r#""cpk_cars"\."model" ="#);
}

#[tokio::test]
async fn associations__test_cpk_model_has_many_records_by_id_attribute() {
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::find((979_687_674, GROCERIES_ORDER))
        .on(&tx)
        .await
        .unwrap();
    let mut agreements = Vec::new();
    for _ in 0..2 {
        let agreement = CrOrderAgreement::new()
            .set(CrOrderAgreement::order_id, Some(GROCERIES_ORDER))
            .set(CrOrderAgreement::signature, "signed")
            .create()
            .on(&tx)
            .await
            .unwrap();
        agreements.push(agreement);
    }
    let found = order
        .related(CrOrder::order_agreements)
        .order(CrOrderAgreement::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    agreements.sort_by_key(|a| a.id);
    check("L250#0", &found);
    loco_orm_conformance::oracle::check_pair_equal("L250#0", &agreements.ser(), &found.ser());
}

#[tokio::test]
async fn associations__test_model_with_composite_query_constraints_has_many_association_sql() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let blog_post = ShBlogPost::find((GREAT_POST_BLOG, GREAT_POST))
        .on(&tx)
        .await
        .unwrap();
    let (_comments, sql) = capture(blog_post.related(ShBlogPost::comments).all().on(&tx)).await;
    let first = sql.statements.first().unwrap();
    check_match("L287", first, r#""sharded_comments"\."blog_post_id" ="#);
    check_match("L288", first, r#""sharded_comments"\."blog_id" ="#);
}

#[tokio::test]
async fn associations__test_polymorphic_belongs_to_uses_parent_query_constraints() {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts"]).await;
    let tx = cx.tx().await;
    let parent_post = ShBlogPost::find((GREAT_POST_BLOG, GREAT_POST))
        .on(&tx)
        .await
        .unwrap();
    let parent = AgShParent::ShBlogPost(CompositeKey((GREAT_POST_BLOG, GREAT_POST)));
    let child = AgShPost::new()
        .set(AgShPost::title, "Child post")
        .set(AgShPost::blog_id, parent_post.blog_id)
        .set(AgShPost::parent, parent)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let child = child.reload().on(&tx).await.unwrap();
    let query = AgShPost::query()
        .filter(AgShPost::id.eq(child.id))
        .includes(AgShPost::parent);
    let loaded = query.all().on(&tx).await.unwrap();
    check("L308", &loaded[0].parent());
}

#[tokio::test]
async fn associations__test_preloads_model_with_query_constraints_by_explicitly_configured_fk_and_pk(
) {
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    let comments = ShComment::query()
        .filter(ShComment::id.eq(GREAT_COMMENT))
        .includes(ShComment::blog_post_by_id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L315#0", &comments[0].blog_post_by_id());
    let blog_post = comments[0]
        .related(ShComment::blog_post)
        .first()
        .on(&tx)
        .await;
    check("L315#0", &blog_post);
}

/// `order.books.create!(id: [store_id, 4])` then `book.order`: the order read back through the
/// book is the order with the book counted (D1200; the identity `assert_same` is the value).
#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_primary_key_sets_inverse_of() {
    use loco_orm_conformance::ar::cr::CrBook;
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    let order = CrOrder::find((979_687_674, GROCERIES_ORDER))
        .on(&tx)
        .await
        .unwrap();
    let book = order
        .assoc(CrOrder::books)
        .build(
            CrBook::new()
                .set(CrBook::author_id, Id::new(979_687_674))
                .set(CrBook::id, 4)
                .set(CrBook::title, "Book"),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `book.order.books.first.order`: the order each book was read through, without a statement of its own.
    let order = book
        .related(CrBook::order)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (through, sql) = capture(async {
        order
            .related(CrOrder::books)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap()
    })
    .await;
    // One statement, the books: the order is the one in hand.
    let one_read = sql.statements.len() == 1;
    check("L163", &through.order().filter(|_| one_read));
}

/// `order.books_with_composite_primary_key.create!` then `Cpk::BookWithNonCpkOrder.find(book.id)`:
/// the non-cpk order is found over `(shop_id, id)` (D1200).
#[tokio::test]
async fn associations__test_belongs_to_a_model_with_composite_association_primary_key_sets_inverse_of(
) {
    use loco_orm_conformance::ar::kq::{KqBookWithNonCpkOrder, KqNonCpkOrder};
    let cx = Cx::new(&["cpk_orders", "cpk_books"]).await;
    let tx = cx.tx().await;
    let order = KqNonCpkOrder::find(Id::new(GROCERIES_ORDER))
        .on(&tx)
        .await
        .unwrap();
    let book = order
        .assoc(KqNonCpkOrder::books_with_composite_primary_key)
        .build(
            KqBookWithNonCpkOrder::new()
                .set(KqBookWithNonCpkOrder::author_id, 979_687_674)
                .set(KqBookWithNonCpkOrder::id, 4)
                .set(KqBookWithNonCpkOrder::title, "Book"),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = KqBookWithNonCpkOrder::find((book.author_id, book.id))
        .on(&tx)
        .await
        .unwrap();
    let got = book
        .related(KqBookWithNonCpkOrder::non_cpk_order)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `associated_order.books_with_composite_primary_key.to_a.find { .. }.non_cpk_order`
    let (books, sql) = capture(async {
        got.related(KqNonCpkOrder::books_with_composite_primary_key)
            .all()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    let through = books.iter().find(|b| b.id == book.id).unwrap();
    let one_read = sql.statements.len() == 1;
    check("L175", &through.non_cpk_order().filter(|_| one_read));
}
