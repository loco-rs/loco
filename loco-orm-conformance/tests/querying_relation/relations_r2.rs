//! `relations_test.rb`: relation state (unit R2, D171): `size`, `empty?`, `many?`, `none?`,
//! `one?`, `loaded?`.
//!
//! A [`Query`] holds no rows (D61: no implicit loading), so every predicate on it is one
//! statement and it is never `loaded?` (those `assert_not_predicate .., :loaded?` lines have
//! nothing to check and are left out by name). `Query::load` returns the `Loaded` handle whose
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

/// Why `none?(Comment)` and `one?(Post)` on loaded posts are not asked.
const A_CLASS: &str = "`===` with a class: every row of a `Loaded<Post>` is a `Post` by its type";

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
    unchecked("L1177", &["refute_predicate"], NO_ROWS);
    let (empty, sql) = capture(Post::filter(Post::title.eq("")).is_empty().on(&tx)).await;
    check("L1180", &counted(&sql, empty.unwrap()));
    unchecked("L1181", &["refute_predicate"], NO_ROWS);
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
    unchecked("L1233", &["refute_predicate"], NO_ROWS);
    check(
        "L1235",
        &!Post::query().limit(1).many().on(&tx).await.unwrap(),
    );
    unchecked("L1236", &["refute_predicate"], NO_ROWS);
}

#[tokio::test]
async fn relations__test_none() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().has_none().on(&tx)).await;
    check("L1241/0:refute", &r.unwrap());
    check("L1241", &sql.statements.len());
    unchecked("L1245", &["refute_predicate"], NO_ROWS);
    // The block forms load once and read the rows.
    let (r, sql) = capture(Post::query().load().on(&tx)).await;
    let rows = r.unwrap();
    check("L1247/0:assert", &rows.none_of(|p| *p.id.get() < 0));
    check("L1247/1:refute", &rows.none_of(|p| *p.id.get() == 1));
    unchecked("L1247/3:assert", &["assert"], A_CLASS);
    unchecked("L1247/4:refute", &["refute"], A_CLASS);
    check("L1247", &sql.statements.len());
    check("L1255", &rows.loaded());
}

#[tokio::test]
async fn relations__test_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().exactly_one().on(&tx)).await;
    check("L1260/0:refute", &r.unwrap());
    check("L1260", &sql.statements.len());
    unchecked("L1264", &["refute_predicate"], NO_ROWS);
    let (r, sql) = capture(Post::query().load().on(&tx)).await;
    let rows = r.unwrap();
    check("L1266/0:refute", &rows.one_of(|p| *p.id.get() < 3));
    check("L1266/2:assert", &rows.one_of(|p| *p.id.get() == 1));
    unchecked("L1266/3:refute", &["refute"], A_CLASS);
    unchecked("L1266/5:refute", &["refute"], A_CLASS);
    check("L1266", &sql.statements.len());
    check("L1274", &rows.loaded());
}

#[tokio::test]
async fn relations__test_one_with_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (r, sql) = capture(Post::query().exactly_one().on(&tx)).await;
    check("L1279", &counted(&sql, !r.unwrap()));
    let first = Post::query().first().on(&tx).await.unwrap().unwrap();
    Post::filter(Post::id.ne(first.id))
        .destroy_all()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1285",
        &i64::try_from(Post::query().size().on(&tx).await.unwrap()).unwrap(),
    );
    check("L1286", &Post::query().exactly_one().on(&tx).await.unwrap());
}
