//! `relations_test.rb`.

use loco_orm_conformance::ar::assoc;
use loco_orm_conformance::ar::assoc::r3::RAuthor;
use loco_orm_conformance::models::{Post, Topic};
use loco_orm_conformance::oracle::unchecked;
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
    let reversed = Topic::query().order(Topic::id.asc()).reverse_order();
    let (topics, sql) = capture(reversed.all().on(&tx)).await;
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
    let (rows, sql) = Box::pin(capture(async {
        let david = RAuthor::query().find(1).on(&tx).await?;
        let inner = RAuthor::query()
            .joins(RAuthor::posts)
            .filter(RAuthor::id.eq(david.id))
            .select(RAuthor::id);
        RAuthor::filter(RAuthor::id.in_query(inner))
            .all()
            .on(&tx)
            .await
    }))
    .await;
    check("L996/0:assert_equal", &rows);
    check("L996", &sql.statements.len().saturating_sub(1));
    check_sql("L996", &sql);
}

#[tokio::test]
async fn relations__test_find_all_using_where_with_relation_with_select_to_build_subquery() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Author.where(name: Author.where(id: david.id).select(:name))`.
    let (rows, sql) = Box::pin(capture(async {
        let david = RAuthor::query().find(1).on(&tx).await?;
        let inner = RAuthor::filter(RAuthor::id.eq(david.id)).select(RAuthor::name);
        RAuthor::filter(RAuthor::name.in_query(inner))
            .all()
            .on(&tx)
            .await
    }))
    .await;
    check("L1004/0:assert_equal", &rows);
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

/// `Reader` of a [`ReadPost`].
#[model(table_name = "readers")]

pub struct PostReader {
    pub id: Id<PostReader>,
    pub post_id: i32,
    pub person_id: i32,
    #[column(default)]
    pub skimmer: Option<bool>,
    pub first_post_id: Option<i32>,
}
loco_orm_conformance::ser_model!(PostReader);

/// `Post`: `has_many :readers`, every column.
#[model(table_name = "posts")]
#[has_many(readers: PostReader, foreign_key = post_id)]
pub struct ReadPost {
    pub id: Id<ReadPost>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}
loco_orm_conformance::ser_model!(ReadPost);

/// `Comment`: `belongs_to :post`, every column.
#[model(table_name = "comments")]
#[belongs_to(post: ReadPost, counter_cache = legacy_comments_count)]
pub struct PostComment {
    pub id: Id<PostComment>,
    pub post_id: Id<ReadPost>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<i64>,
    pub author_type: Option<String>,
    pub author_id: Option<i64>,
    pub resource_id: Option<String>,
    pub resource_type: Option<String>,
    pub origin_id: Option<i32>,
    pub origin_type: Option<String>,
    pub developer_id: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}
impl Ser for PostComment {
    /// `enum :label, [:default, :child]`: Rails records the name, the column holds the index.
    fn ser(&self) -> serde_json::Value {
        let mut v = loco_orm_conformance::ser::record(self);
        if let Some(label) = self.label {
            let name = if label == 0 { "default" } else { "child" };
            v["attributes"]["label"] = serde_json::json!(name);
        }
        v
    }
}

#[tokio::test]
async fn relations__test_preloading_with_associations_and_merges() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = ReadPost::new()
        .set(ReadPost::title, "Uhuu")
        .set(ReadPost::body, "body")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let reader = PostReader::new()
        .set(PostReader::post_id, i32::try_from(*post.id.get()).unwrap())
        .set(PostReader::person_id, 1)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = PostComment::new()
        .set(PostComment::post_id, post.id)
        .set(PostComment::body, "body")
        .create()
        .on(&tx)
        .await
        .unwrap();
    unchecked(
        "L716",
        &["refute_respond_to"],
        "a method the comment has not is a compile error",
    );
    // `assert_equal`: the record when it is the one made above (the post by its key, as Rails
    // compares: the comment has counted itself on the stored row).
    macro_rules! check_loaded {
        ($found:expr, $comment:literal, $block:literal) => {{
            let result = $found.unwrap();
            check($comment, &(**result == comment).then(|| (**result).clone()));
            let ((loaded, readers), sql) =
                capture(async { (result.post(), result.post().readers().to_vec()) }).await;
            check(
                concat!($block, "/0:assert_equal"),
                &(loaded.id == post.id).then(|| (**loaded).clone()),
            );
            check(
                concat!($block, "/2:assert_equal"),
                &(readers == [reader.clone()]).then_some(readers),
            );
            check($block, &sql.statements.len());
        }};
    }
    // `Comment.joins(:post).merge(Post.preload(:readers).joins(:readers).where(title: "Uhuu"))`:
    // the loads of the merged query come with it, under `post`.
    let post_rel = ReadPost::query()
        .preload(ReadPost::readers)
        .joins(ReadPost::readers)
        .filter(ReadPost::title.eq("Uhuu"));
    let found = PostComment::query()
        .joins(PostComment::post)
        .merge_joined_loading(PostComment::post, post_rel)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_loaded!(found.first(), "L720", "L722");
    // `Post.includes(:readers).where(title: "Uhuu")`, and `first`.
    let post_rel = ReadPost::query()
        .includes(ReadPost::readers)
        .filter(ReadPost::title.eq("Uhuu"));
    let found = PostComment::query()
        .joins(PostComment::post)
        .merge_joined_loading(PostComment::post, post_rel)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_loaded!(found.as_ref(), "L729", "L731");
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
