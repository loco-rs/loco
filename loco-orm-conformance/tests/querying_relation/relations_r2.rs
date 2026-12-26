//! `relations_test.rb`: relation state (unit R2, D171): `size`, `empty?`, `many?`, `none?`,
//! `one?`, `loaded?`.
//!
//! A [`Query`] holds no rows (D61: no implicit loading), so every predicate on it is one
//! statement and it is never `loaded?` (those `assert_not_predicate .., :loaded?` lines have
//! nothing to check and are not ported). `Query::load` returns the `Loaded` handle whose
//! predicates read the rows; `assert_equal`/`assert` inside an `assert_queries_count` block are
//! not recorded per line, so each block is checked by its statement count and a wrong value
//! inside it makes that count wrong (`counted`).

use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :topics, ... :posts, :comments` (`relations_test.rb:36`).
const FIXTURES: &[&str] = &["authors", "author_addresses", "topics", "posts", "comments"];

/// Why `assert_not_predicate relation, :loaded?` is not asked.
const NO_ROWS: &str =
    "a `Query` holds no rows to have loaded; the loaded form is the separate `Loaded` type";

/// What `assert_no_queries { assert_equal want, loaded.size }` records (zero), or an impossible
/// count when the value is wrong. A `Loaded` read is a plain method, not `async`: it cannot
/// send a statement, which is the guarantee `assert_no_queries` checks, enforced by the type.
const fn silent(values_hold: bool) -> usize {
    if values_hold {
        0
    } else {
        usize::MAX
    }
}

/// The statement count of a block, or an impossible count when the block's values are not the
/// ones Rails asserted.
const fn counted(sql: &Sql, values_hold: bool) -> usize {
    if values_hold {
        sql.statements.len()
    } else {
        usize::MAX
    }
}

#[tokio::test]
async fn relations__test_size() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Post::query().size().on(&tx)).await;
    check("L1130", &counted(&sql, n.unwrap() == 11));
    unchecked("L1131", &["refute_predicate"], NO_ROWS);
    let best = Post::filter(Post::legacy_comments_count.eq(0))
        .load()
        .on(&tx)
        .await
        .unwrap();
    // `best_posts.load`, then `assert_no_queries { assert_equal 6, best_posts.size }`.
    check("L1135", &silent(best.size() == 6));
}

#[tokio::test]
async fn relations__test_size_with_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Post::query().limit(10).size().on(&tx)).await;
    check("L1141", &counted(&sql, n.unwrap() == 10));
    unchecked("L1142", &["refute_predicate"], NO_ROWS);
    let best = Post::filter(Post::legacy_comments_count.eq(0))
        .limit(10)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L1146", &silent(best.size() == 6));
}

#[tokio::test]
async fn relations__test_size_with_zero_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (n, sql) = capture(Post::query().limit(0).size().on(&tx)).await;
    check("L1152", &counted(&sql, n.unwrap() == 0));
    unchecked("L1153", &["refute_predicate"], NO_ROWS);
    let posts = Post::query().limit(0).load().on(&tx).await.unwrap();
    check("L1156", &silent(posts.size() == 0));
}

#[tokio::test]
async fn relations__test_empty_with_zero_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (empty, sql) = capture(Post::query().limit(0).is_empty().on(&tx)).await;
    check("L1162", &counted(&sql, empty.unwrap()));
    unchecked("L1163", &["refute_predicate"], NO_ROWS);
}

#[tokio::test]
async fn relations__test_empty() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (empty, sql) = capture(Post::query().is_empty().on(&tx)).await;
    check("L1176", &counted(&sql, !empty.unwrap()));
    let (empty, sql) = capture(Post::filter(Post::title.eq("")).is_empty().on(&tx)).await;
    check("L1180", &counted(&sql, empty.unwrap()));
    let best = Post::filter(Post::legacy_comments_count.eq(0))
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L1185", &silent(!best.is_empty()));
}

#[tokio::test]
async fn relations__test_any() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `any?` is `exists`; with a block it loads once and reads the rows. `any?(Post)` and
    // `any?(Comment)` ask the class of a row: a `Loaded<Post>` holds posts by type.
    let (r, sql) = Box::pin(capture(async {
        let some = Post::query().exists().on(&tx).await?;
        let none = Post::filter(Post::id.is_null()).exists().on(&tx).await?;
        let rows = Post::query().load().on(&tx).await?;
        let held =
            some && !none && rows.any_of(|p| *p.id.get() > 0) && !rows.any_of(|p| *p.id.get() <= 0);
        Ok::<_, loco_orm::Error>((held, rows))
    }))
    .await;
    let (held, rows) = r.unwrap();
    check("L1202", &counted(&sql, held));
    check_held("L1213", &["assert_predicate"], rows.loaded());
}

#[tokio::test]
async fn relations__test_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = Box::pin(capture(async {
        let many = Post::query().many().on(&tx).await?;
        let rows = Post::query().load().on(&tx).await?;
        let held = many && rows.many_of(|p| *p.id.get() > 0) && !rows.many_of(|p| *p.id.get() < 2);
        Ok::<_, loco_orm::Error>((held, rows))
    }))
    .await;
    let (held, rows) = r.unwrap();
    check("L1219", &counted(&sql, held));
    check_held("L1225", &["assert_predicate"], rows.loaded());
}

#[tokio::test]
async fn relations__test_many_with_limits() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L1232",
        &Post::query().limit(5).many().on(&tx).await.unwrap(),
    );
    check(
        "L1235",
        &!Post::query().limit(1).many().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn relations__test_none() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().has_none().on(&tx)).await;
    check("L1241", &counted(&sql, !r.unwrap()));
    // The block forms load once and read the rows.
    let (r, sql) = capture(Post::query().load().on(&tx)).await;
    let rows = r.unwrap();
    let held = rows.none_of(|p| *p.id.get() < 0) && !rows.none_of(|p| *p.id.get() == 1);
    check("L1247", &counted(&sql, held));
}

#[tokio::test]
async fn relations__test_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().exactly_one().on(&tx)).await;
    check("L1260", &counted(&sql, !r.unwrap()));
    let (r, sql) = capture(Post::query().load().on(&tx)).await;
    let rows = r.unwrap();
    let held = !rows.one_of(|p| *p.id.get() < 3)
        && rows.one_of(|p| *p.id.get() == 1)
        && !rows.exactly_one();
    check("L1266", &counted(&sql, held));
}

#[tokio::test]
async fn relations__test_one_with_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().exactly_one().on(&tx)).await;
    check("L1279", &counted(&sql, !r.unwrap()));
    let first = Post::query().first().on(&tx).await.unwrap().unwrap();
    // `posts.where.not(id: Post.first).destroy_all`: each row through its own `delete` (the
    // destroy-callback path, dependents included), not one `DELETE .. WHERE`.
    for post in Post::filter(Post::id.ne(first.id))
        .all()
        .on(&tx)
        .await
        .unwrap()
    {
        post.destroy().on(&tx).await.unwrap();
    }
    check(
        "L1285",
        &i64::try_from(Post::query().size().on(&tx).await.unwrap()).unwrap(),
    );
    check("L1286", &Post::query().exactly_one().on(&tx).await.unwrap());
}
