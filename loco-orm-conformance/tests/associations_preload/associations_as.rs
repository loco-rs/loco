//! `associations_test.rb` remainder (unit AS, D204): the `PreloaderTest` rows that were not
//! ported or stubbed before. The preloader rows that group statements across record classes, take
//! an `available_records` pool, or read a composite key are gaps with the slug each needs.
use crate::common::gap;
use loco_orm_conformance::ar::as_::{Author, PublishedAuthor, PublishedBook};
use loco_orm_conformance::ar::assoc::a6::MComment;
use loco_orm_conformance::oracle::{
    check_held, check_unordered, known_gap, unchecked, Dialect as OracleDialect,
};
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
        .order(MComment::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    // `Preloader.new(records: comments, associations: [:author, :post]).call`: the `author`
    // through and the `post` read are two statements.
    let (comments, sql) = capture(async {
        MComment::query()
            .includes(MComment::author)
            .includes(MComment::ordinary_post)
            .preload_onto(comments)
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1092", &sql.statements.len());
    let ((), sql) = capture(async {
        for comment in &comments {
            comment.author();
        }
    })
    .await;
    check("L1097", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_group_with_klass() {
    let cx = Cx::new(PRELOAD_FIXTURES).await;
    let tx = cx.tx().await;
    let published_author = PublishedAuthor::new()
        .set(PublishedAuthor::name, "PublishedAuthor")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let published_book = PublishedBook::new()
        .set(PublishedBook::name, "PublishedBook")
        .set(PublishedBook::author_id, *published_author.id.get())
        .set(PublishedBook::isbn, "12345")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let author = Author::new()
        .set(Author::name, "Author")
        .set(Author::published_author_id, published_author.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    loco_orm_conformance::ar::as_::Book::new()
        .set(loco_orm_conformance::ar::as_::Book::name, "Book")
        .set(
            loco_orm_conformance::ar::as_::Book::author_id,
            *author.id.get(),
        )
        .set(loco_orm_conformance::ar::as_::Book::isbn, "67890")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Author.includes(books: [], published_author: { books: [] }).last`
    let result = Author::query()
        .includes(Author::books)
        .includes(Author::published_author.includes(PublishedAuthor::books))
        .last()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let classes: Vec<serde_json::Value> = result
        .published_author()
        .unwrap()
        .books()
        .iter()
        .map(|book| {
            // The class is the Rust type; that the row is the one `PublishedBook.create!` wrote, and not
            // the author's `Book`, is what the loaded values say.
            let stored = book.id == published_book.id && book.name == published_book.name;
            serde_json::json!({ "__class": if stored { PublishedBook::NAME } else { "Book" } })
        })
        .collect();
    check("L1637", &classes);
}

#[tokio::test]
async fn associations__test_preload_can_group_multi_level_ping_pong_through() {
    use loco_orm_conformance::ar::assoc::xd::{
        XdAuthor, XdAuthorFavorite, XdAuthorI, XdPost, XdPostI, XdPostTagging, XdTag,
    };
    let cx = Cx::new(&[
        "posts",
        "comments",
        "authors",
        "author_addresses",
        "tags",
        "taggings",
        "author_favorites",
    ])
    .await;
    let tx = cx.tx().await;
    let find = async |name: &str| {
        XdAuthor::query()
            .filter(XdAuthor::name.eq(name))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap()
    };
    let mary = find("Mary").await;
    let bob = find("Bob").await;
    XdAuthorFavorite::new()
        .set(XdAuthorFavorite::author_id, mary.id)
        .set(XdAuthorFavorite::favorite_author_id, bob.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `{ similar_posts: :comments, favorite_authors: { similar_posts: :comments } }`
    let (loaded, sql) = Box::pin(capture(async {
        Preloader::on(vec![mary.clone()])
            .includes(XdAuthor::similar_posts.includes(XdPost::comments))
            .includes(
                XdAuthor::favorite_authors
                    .includes(XdAuthor::similar_posts.includes(XdPost::comments)),
            )
            .run()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L1187", &sql.statements.len());
    let (read, sql) = capture(async {
        let mary = &loaded[0];
        let own = mary.similar_posts().iter().map(|p| p.comments().len());
        let theirs = mary
            .favorite_authors()
            .iter()
            .flat_map(|a| a.similar_posts().iter().map(|p| p.comments().len()));
        (own.count(), theirs.count())
    })
    .await;
    check("L1192/0:assert", &(read.0 > 0 && read.1 > 0));
    check("L1192", &sql.statements.len());
    check_held(
        "L1201",
        &["assert"],
        loco_orm::RelationInfo::describe(XdPostTagging::tag).scoped,
    );
    check_held(
        "L1202",
        &["refute"],
        !loco_orm::RelationInfo::describe(XdTag::taggings).scoped,
    );
    // `with_automatic_scope_inversing(tag_reflection, taggings_reflection)`: the models that
    // declare `Tagging.tag`'s inverse, so the scope's `includes(:tagging)` is already held.
    let mary = XdAuthorI::query()
        .filter(XdAuthorI::name.eq("Mary"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (_, sql) = Box::pin(capture(async {
        Preloader::on(vec![mary])
            .includes(XdAuthorI::similar_posts.includes(XdPostI::comments))
            .includes(
                XdAuthorI::favorite_authors
                    .includes(XdAuthorI::similar_posts.includes(XdPostI::comments)),
            )
            .run()
            .on(&tx)
            .await
            .unwrap()
    }))
    .await;
    check("L1207", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_does_not_group_same_class_different_scope() {
    use loco_orm_conformance::ar::assoc::xd::{XdAuthor, XdPost, XdPostesque};
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let post = XdPost::find(1).on(&tx).await.unwrap();
    let last = XdAuthor::query()
        .order(XdAuthor::id.desc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `Postesque.create(author: Author.last)`: `author_id` is a string column holding the id.
    let postesque = XdPostesque::new()
        .set(XdPostesque::author_id, last.id.to_string())
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The scopes differ in the generated SQL (`name LIKE '%a%'` on one side): two statements.
    let ((posts, postesques), sql) = capture(async {
        Preloader::on(vec![post.clone()])
            .includes(XdPost::author_with_the_letter_a)
            .also(
                Preloader::on(vec![postesque.clone()])
                    .includes(XdPostesque::author_with_the_letter_a),
            )
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1222", &sql.statements.len());
    let (_, sql) = capture(async {
        (
            posts[0].author_with_the_letter_a().map(|a| a.id),
            postesques[0].author_with_the_letter_a().map(|a| a.id),
        )
    })
    .await;
    check("L1227", &sql.statements.len());
    // The generated SQL is identical, but one scope has preload values: three statements.
    let ((posts, postesques), sql) = capture(async {
        Preloader::on(vec![post])
            .includes(XdPost::author_with_address)
            .also(Preloader::on(vec![postesque]).includes(XdPostesque::author_with_address))
            .run()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L1236", &sql.statements.len());
    let (_, sql) = capture(async {
        (
            posts[0].author_with_address().map(|a| a.id),
            postesques[0].author_with_address().map(|a| a.id),
        )
    })
    .await;
    check("L1241", &sql.statements.len());
}

#[tokio::test]
async fn associations__test_preload_has_many_association_with_composite_foreign_key() {
    use loco_orm_conformance::ar::assoc::ck::CkBlogPost;
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    // `Preloader.new(records: [great_post_blog_one, great_post_blog_two], associations: [:comments])`
    let posts = CkBlogPost::query()
        .filter_keys([(969_142_904, 357_271_355), (308_674_288, 1_055_755_181)])
        .order(CkBlogPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let posts = Preloader::on(posts)
        .includes(CkBlogPost::comments)
        .run()
        .on(&tx)
        .await
        .unwrap();
    let first = posts.iter().find(|p| p.id == 357_271_355).unwrap();
    unchecked(
        "L1489",
        &["assert_predicate"],
        "the accessor exists only on a row loaded with the relation",
    );
    check_unordered("L1490", &first.comments().to_vec());
}

#[tokio::test]
async fn associations__test_preload_belongs_to_association_with_composite_foreign_key() {
    use loco_orm_conformance::ar::assoc::ck::CkComment;
    let cx = Cx::new(&["sharded_blogs", "sharded_blog_posts", "sharded_comments"]).await;
    let tx = cx.tx().await;
    // `Preloader.new(records: [great_comment_blog_post_one, great_comment_blog_post_two], associations: :blog_post)`
    let comments = CkComment::query()
        .filter(CkComment::id.in_list([Id::new(798_232_039), Id::new(70_386_037)]))
        .order(CkComment::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let comments = Preloader::on(comments)
        .includes(CkComment::blog_post)
        .run()
        .on(&tx)
        .await
        .unwrap();
    let comment = comments
        .iter()
        .find(|c| c.id == Id::new(798_232_039))
        .unwrap();
    unchecked(
        "L1499",
        &["assert_predicate"],
        "the accessor exists only on a row loaded with the relation",
    );
    check("L1500", &comment.blog_post());
}

#[tokio::test]
async fn associations__test_preload_has_many_through_association_with_composite_query_constraints()
{
    use loco_orm_conformance::ar::assoc::ck::{CkBlogPostTag, CkTag};
    let cx = Cx::new(&[
        "sharded_blogs",
        "sharded_blog_posts",
        "sharded_tags",
        "sharded_blog_posts_tags",
    ])
    .await;
    let tx = cx.tx().await;
    // `short_read_blog_one` and `breaking_news_blog_2`
    let tags = CkTag::query()
        .filter_keys([(969_142_904, 903_601_338), (308_674_288, 684_946_826)])
        .order(CkTag::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let tags = Preloader::on(tags)
        .includes(CkTag::blog_posts)
        .run()
        .on(&tx)
        .await
        .unwrap();
    unchecked(
        "L1519",
        &["assert"],
        "the accessor exists only on a row loaded with the relation",
    );
    let tag = tags.iter().find(|t| t.id == 903_601_338).unwrap();
    let expected = CkBlogPostTag::query()
        .filter(CkBlogPostTag::blog_id.eq(tag.blog_id))
        .filter(CkBlogPostTag::tag_id.eq(tag.id))
        .select(CkBlogPostTag::blog_post_id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_unordered("L1525", &expected);
    check("L1525/1:refute", &expected.is_empty());
    let mut loaded: Vec<i64> = tag.blog_posts().iter().map(|p| p.id).collect();
    loaded.sort_unstable();
    check("L1527", &loaded);
}

#[tokio::test]
async fn associations__test_preloads_has_many_on_model_with_a_composite_primary_key_through_id_attribute(
) {
    use loco_orm_conformance::ar::cr::{CrOrder, CrOrderAgreement};
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    // `cpk_groceries_order_2`
    let order = CrOrder::find((594_381_122, 115_020_421))
        .on(&tx)
        .await
        .unwrap();
    let agreements = CrOrderAgreement::query()
        .filter(CrOrderAgreement::order_id.eq(order.id))
        .order(CrOrderAgreement::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1535", &agreements);
    check("L1535/1:refute", &agreements.is_empty());
    let related = order
        .related(CrOrder::order_agreements)
        .order(CrOrderAgreement::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1536", &related);
    let (loaded, sql) = capture(
        CrOrder::query()
            .filter(CrOrder::id.eq(115_020_421))
            .includes(CrOrder::order_agreements)
            .all()
            .on(&tx),
    )
    .await;
    check("L1543", &sql.statements.len());
    check_match(
        "L1549",
        sql.statements.last().unwrap(),
        r#"SELECT.*WHERE.* "cpk_order_agreements"\."order_id" = (\?|(\d+)|\$\d)$"#,
    );
    let loaded = loaded.unwrap();
    let mut sorted = loaded[0].order_agreements().to_vec();
    sorted.sort_by_key(|a| a.id);
    check("L1550", &sorted);
}

#[tokio::test]
async fn associations__test_preloads_belongs_to_a_composite_primary_key_model_through_id_attribute()
{
    use loco_orm_conformance::ar::cr::CrOrderAgreement;
    let cx = Cx::new(&["cpk_orders", "cpk_order_agreements"]).await;
    let tx = cx.tx().await;
    // `order_agreement_three`
    let agreement = CrOrderAgreement::find(Id::new(390_138_791))
        .on(&tx)
        .await
        .unwrap();
    let order = agreement
        .related(CrOrderAgreement::order)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L1556", &order);
    let (loaded, sql) = capture(
        CrOrderAgreement::query()
            .filter(CrOrderAgreement::id.eq(agreement.id))
            .includes(CrOrderAgreement::order)
            .all()
            .on(&tx),
    )
    .await;
    check("L1563", &sql.statements.len());
    check_match(
        "L1569",
        sql.statements.last().unwrap(),
        r#"SELECT.*WHERE.* "cpk_orders"\."id" = (\?|(\d+)|\$\d)$"#,
    );
    let loaded = loaded.unwrap();
    check("L1570", &loaded[0].order());
}
