//! `relations_test.rb`.

use loco_orm_conformance::ar::assoc;
use loco_orm_conformance::models::{Post, Topic};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :topics, ... :posts, :comments` (`relations_test.rb:36`).
const FIXTURES: &[&str] = &["authors", "author_addresses", "topics", "posts", "comments"];

#[tokio::test]
async fn relations__test_finding_with_assoc_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order(id: :desc)`.
    let (topics, sql) = capture(Topic::query().order(Topic::id.desc()).all().on(&tx)).await;
    check("L287", &topics.as_ref().ok().map(Vec::len));
    check_sql("L287", &sql);
    // The next assertion reads `topics.first.title` (the relation is already loaded in Rails).
    let first = topics.map(|rows| rows.into_iter().next().map(|t| t.title));
    check("L288", &first.map(Option::flatten));
}

#[tokio::test]
async fn relations__test_finding_with_reversed_assoc_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order(id: :asc).reverse_order` is the direction written flipped (SPEC 4.3).
    let (topics, sql) = capture(Topic::query().order(Topic::id.desc()).all().on(&tx)).await;
    check("L299", &topics.as_ref().ok().map(Vec::len));
    check_sql("L299", &sql);
    let first = topics.map(|rows| rows.into_iter().next().map(|t| t.title));
    check("L300", &first.map(Option::flatten));
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_with_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.where(id: Author.joins(:posts).where(id: david.id))` is one statement: the
    // relation is a subquery. `authors(:david)` is read before the counted block, but its
    // statement is in the recorded window, so both are captured.
    let (_, sql) = Box::pin(capture(async {
        let david = assoc::Author::query().find(1).on(&tx).await?;
        let inner = assoc::Author::query()
            .joins(assoc::Author::posts)
            .filter(assoc::Author::id.eq(david.id))
            .select(assoc::Author::id);
        assoc::Author::filter(assoc::Author::id.in_query(inner))
            .all()
            .on(&tx)
            .await
    }))
    .await;
    check("L996", &sql.statements.len().saturating_sub(1));
    check_sql("L996", &sql);
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_with_select_to_build_subquery() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.where(name: Author.where(id: david.id).select(:name))`.
    let (_, sql) = Box::pin(capture(async {
        let david = assoc::Author::query().find(1).on(&tx).await?;
        let inner =
            assoc::Author::filter(assoc::Author::id.eq(david.id)).select(assoc::Author::name);
        assoc::Author::filter(assoc::Author::name.in_query(inner))
            .all()
            .on(&tx)
            .await
    }))
    .await;
    check("L1004", &sql.statements.len().saturating_sub(1));
    check_sql("L1004", &sql);
}

#[tokio::test]
async fn relations__test_count_with_distinct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `posts.distinct(true).count(:comments_count)`; the column is `legacy_comments_count`.
    let distinct = Post::query().select(count_distinct(Post::legacy_comments_count));
    let (n, sql) = capture(distinct.one().on(&tx)).await;
    check("L1070", &n);
    check_sql("L1070", &sql);
    let plain = Post::query().select(count_of(Post::legacy_comments_count));
    let (n, sql) = capture(plain.one().on(&tx)).await;
    check("L1071", &n);
    check_sql("L1071", &sql);
    let by_select = Post::query().select(Post::legacy_comments_count).distinct();
    let (n, sql) = capture(by_select.count_values().on(&tx)).await;
    check("L1073", &n);
    check_sql("L1073", &sql);
    let by_select = Post::query().select(Post::legacy_comments_count);
    let (n, sql) = capture(by_select.count_values().on(&tx)).await;
    check("L1074", &n);
    check_sql("L1074", &sql);
}

#[tokio::test]
async fn relations__test_preloading_with_associations_and_merges() {
    use loco_orm_conformance::ar::assoc::cb::{MpComment, MpPost, MpReader};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = MpPost::new()
        .set(MpPost::title, "Uhuu")
        .set(MpPost::body, "body")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let _reader = MpReader::new()
        .set(MpReader::post_id, i32::try_from(*post.id.get()).unwrap())
        .set(MpReader::person_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = MpComment::new()
        .set(MpComment::post_id, post.id)
        .set(MpComment::body, "body")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Post.preload(:readers).joins(:readers).where(title: "Uhuu")` merged into `Comment.joins(:post)`:
    // the merged query's loads come with it, under `post`.
    let post_rel = MpPost::query()
        .includes(MpPost::readers)
        .joins(MpPost::readers)
        .filter(MpPost::title.eq("Uhuu"));
    let found = MpComment::query()
        .joins(MpComment::post)
        .merge_joined_loading(MpComment::post, post_rel)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let result = found.first().unwrap();
    // `assert_no_queries { result_comment.post.readers.to_a }`: the readers are loaded.
    let readers = result.post().readers().to_vec();
    check("L720/0:assert", &(result.id == comment.id));
    check("L722/1:assert", &(result.post().id == post.id));
    check("L722/2:assert_equal", &readers);
    check("L729/0:assert", &(result.id == comment.id));
    check("L731/2:assert_equal", &readers);
}

// `skip_query_cache!` (D119): `Post.cache { .. }` is a `Cached` over the transaction.

#[tokio::test]
async fn relations__test_skip_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let all = || assoc::q2::Post::query().all().on(&cache);
    let (_, sql) = Box::pin(capture(async {
        let _ = all().await;
        all().await
    }))
    .await;
    check("L2457", &sql.statements.len());
    let skip = || assoc::q2::Post::query().skip_query_cache().all().on(&cache);
    let (_, sql) = Box::pin(capture(async {
        let _ = skip().await;
        skip().await
    }))
    .await;
    check("L2462", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_skip_query_cache_with_an_eager_load() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let eager = |skip: bool| {
        let q = assoc::q2::Post::query().eager_load(assoc::q2::Post::comments);
        if skip {
            q.skip_query_cache()
        } else {
            q
        }
    };
    let (_, sql) = capture(async {
        let _ = eager(false).all().on(&cache).await;
        eager(false).all().on(&cache).await
    })
    .await;
    check("L2471", &sql.statements.len());
    let (_, sql) = capture(async {
        let _ = eager(true).all().on(&cache).await;
        eager(true).all().on(&cache).await
    })
    .await;
    check("L2476", &sql.statements.len());
}

#[tokio::test]
async fn relations__test_skip_query_cache_with_a_preload() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // The preload is one more statement, and it skips the cache with its parent.
    let preload = || assoc::q2::Post::query().includes(assoc::q2::Post::comments);
    let (_, sql) = Box::pin(capture(async {
        let _ = preload().all().on(&cache).await;
        preload().all().on(&cache).await
    }))
    .await;
    check("L2485", &sql.statements.len());
    let (_, sql) = Box::pin(capture(async {
        let _ = preload().skip_query_cache().all().on(&cache).await;
        preload().skip_query_cache().all().on(&cache).await
    }))
    .await;
    check("L2490", &sql.statements.len());
}

// ---- STI row (unit T3, D126) -------------------------------------------------------------------
mod sti {
    use loco_orm_conformance::ar::assoc::t3::{Author, Post, SpecialComment};
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &[
        "authors",
        "author_addresses",
        "topics",
        "entrants",
        "developers",
        "people",
        "companies",
        "developers_projects",
        "accounts",
        "categories",
        "categorizations",
        "categories_posts",
        "posts",
        "comments",
        "tags",
        "taggings",
        "cars",
        "minivans",
    ];

    /// `Author.eager_load(posts: { special_comments: { post: [..] } })`: the preload reaches
    /// the STI associations, as in the cascaded port.
    #[tokio::test]
    async fn relations__test_eager_association_loading_of_stis_with_multiple_references() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let authors = Author::query()
            .eager_load(
                Author::posts.eager_load(
                    Post::special_comments.eager_load(
                        SpecialComment::post
                            .eager_load(Post::special_comments)
                            .eager_load(Post::very_special_comment),
                    ),
                ),
            )
            .order(raw_expr::<String>("comments.body"))
            .order(raw_expr::<String>("very_special_comments_posts.body"))
            .filter(loco_orm::raw::condition("posts.id = 4"))
            .all()
            .on(&tx)
            .await
            .unwrap();
        let plain: Vec<&Author> = authors.iter().map(|a| &**a).collect();
        check("L626", &plain);
        let post = authors[0]
            .posts()
            .iter()
            .find(|p| p.id.into_inner() == 4)
            .unwrap();
        let (_, sql) = capture(async {
            let back = post.special_comments()[0].post();
            (
                back.special_comments().len(),
                back.very_special_comment().is_some(),
            )
        })
        .await;
        check("L627", &sql.statements.len());
    }
}
