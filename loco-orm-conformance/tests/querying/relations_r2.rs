//! `relations_test.rb`: relation state (unit R2, D171): `size`, `empty?`, `many?`, `none?`,
//! `one?`, `loaded?`.
//!
//! A [`Query`] holds no rows (D61: no implicit loading), so every predicate on it is one
//! statement and it is never `loaded?` (`assert_not_predicate .., :loaded?` is `true` here, the
//! value Rails recorded for the passing refutation). `Query::load` returns the `Loaded` handle
//! whose predicates read the rows. `assert_queries_count(n)` is the number of statements
//! `capture` saw; `assert_no_queries` is zero. The values inside a block are plain `assert!`s:
//! the oracle records only the block's count.

use loco_orm::Loaded;
use loco_orm_conformance::models::{Comment, Post};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :topics, ... :posts, :comments` (`relations_test.rb:36`).
const FIXTURES: &[&str] = &["authors", "author_addresses", "topics", "posts", "comments"];

/// A relation nobody loaded (Rails `loaded?` false): a `Query` is always this.
fn unloaded() -> Loaded<Post> {
    Loaded::default()
}

fn queries(sql: &Sql) -> usize {
    sql.statements.len()
}

#[tokio::test]
async fn relations__test_size() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Post::query().size(&tx)).await;
    check("L1130", &queries(&sql));
    check("L1131", &!unloaded().is_loaded());
    let best = Post::filter(Post::legacy_comments_count.eq(0))
        .load(&tx)
        .await
        .unwrap();
    let (n, sql) = capture(async { best.size() }).await;
    check("L1135", &queries(&sql));
}

#[tokio::test]
async fn relations__test_size_with_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Post::query().limit(10).size(&tx)).await;
    check("L1141", &queries(&sql));
    check("L1142", &!unloaded().is_loaded());
    let best = Post::filter(Post::legacy_comments_count.eq(0))
        .limit(10)
        .load(&tx)
        .await
        .unwrap();
    let (n, sql) = capture(async { best.size() }).await;
    check("L1146", &queries(&sql));
}

#[tokio::test]
async fn relations__test_size_with_zero_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Post::query().limit(0).size(&tx)).await;
    check("L1152", &queries(&sql));
    check("L1153", &!unloaded().is_loaded());
    let posts = Post::query().limit(0).load(&tx).await.unwrap();
    let (n, sql) = capture(async { posts.size() }).await;
    check("L1156", &queries(&sql));
}

#[tokio::test]
async fn relations__test_empty_with_zero_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (empty, sql) = capture(Post::query().limit(0).is_empty(&tx)).await;
    check("L1162", &queries(&sql));
    check("L1163", &!unloaded().is_loaded());
}

#[tokio::test]
async fn relations__test_empty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (empty, sql) = capture(Post::query().is_empty(&tx)).await;
    check("L1176", &queries(&sql));
    check("L1177", &!unloaded().is_loaded());
    let (empty, sql) = capture(Post::filter(Post::title.eq("")).is_empty(&tx)).await;
    check("L1180", &queries(&sql));
    check("L1181", &!unloaded().is_loaded());
    let best = Post::filter(Post::legacy_comments_count.eq(0))
        .load(&tx)
        .await
        .unwrap();
    let (empty, sql) = capture(async { best.is_empty() }).await;
    check("L1185", &queries(&sql));
}

#[tokio::test]
async fn relations__test_any() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Three statements: `exists`, `exists` on no row, and the load the block form reads.
    let (r, sql) = capture(async {
        let some = Post::query().exists(&tx).await?;
        let none = Post::filter(Post::id.is_null()).exists(&tx).await?;
        let rows = Post::query().load(&tx).await?;
        Ok::<_, loco_orm::Error>((some, none, rows))
    })
    .await;
    let (some, none, rows) = r.unwrap();
    check("L1202", &queries(&sql));
    check("L1213", &rows.is_loaded());
}

#[tokio::test]
async fn relations__test_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(async {
        let many = Post::query().many(&tx).await?;
        let rows = Post::query().load(&tx).await?;
        Ok::<_, loco_orm::Error>((many, rows))
    })
    .await;
    let (many, rows) = r.unwrap();
    check("L1219", &queries(&sql));
    check("L1225", &rows.is_loaded());
}

#[tokio::test]
async fn relations__test_many_with_limits() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L1232", &Post::query().limit(5).many(&tx).await.unwrap());
    check("L1233", &!unloaded().is_loaded());
    check("L1235", &!Post::query().limit(1).many(&tx).await.unwrap());
    check("L1236", &!unloaded().is_loaded());
}

#[tokio::test]
async fn relations__test_none() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().has_none(&tx)).await;
    check("L1241", &queries(&sql));
    check("L1245", &!unloaded().is_loaded());
    let (r, sql) = capture(async { Post::query().load(&tx).await }).await;
    let rows = r.unwrap();
    check("L1247", &queries(&sql));
    check("L1255", &rows.is_loaded());
}

#[tokio::test]
async fn relations__test_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().exactly_one(&tx)).await;
    check("L1260", &queries(&sql));
    check("L1264", &!unloaded().is_loaded());
    let (r, sql) = capture(async { Post::query().load(&tx).await }).await;
    let rows = r.unwrap();
    check("L1266", &queries(&sql));
    check("L1274", &rows.is_loaded());
}

#[tokio::test]
async fn relations__test_one_with_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().exactly_one(&tx)).await;
    check("L1279", &queries(&sql));
    let first = Post::query().first(&tx).await.unwrap().unwrap();
    // `posts.where.not(id: Post.first).destroy_all`: the comments and taggings go with them.
    Comment::filter(Comment::post_id.ne(i32::try_from(*first.id.get()).unwrap()))
        .delete_all(&tx)
        .await
        .unwrap();
    Post::filter(Post::id.ne(first.id))
        .delete_all(&tx)
        .await
        .unwrap();
    check(
        "L1285",
        &i64::try_from(Post::query().size(&tx).await.unwrap()).unwrap(),
    );
    check("L1286", &Post::query().exactly_one(&tx).await.unwrap());
}
