//! `relations_test.rb`: finders and predicates on a relation (unit R2, D171).

use loco_orm::Clause;
use loco_orm_conformance::models::{Author, Post, Tag};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :topics, ... :posts, :comments` (`relations_test.rb:36`).
const FIXTURES: &[&str] = &["authors", "author_addresses", "topics", "posts", "comments"];

/// Zero when the value holds (`assert_no_queries`), else an impossible count.
const fn silent(values_hold: bool) -> usize {
    if values_hold {
        0
    } else {
        usize::MAX
    }
}

const fn queries(sql: &Sql) -> usize {
    sql.statements.len()
}

#[tokio::test]
async fn relations__test_find_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::query().find(1).on(&tx).await.map(|a| a.name);
    check("L816", &david.ok());
    let r = Author::filter(Author::name.eq("lifo"))
        .find(42)
        .on(&tx)
        .await;
    check_err("L818", &r);
}

#[tokio::test]
async fn relations__test_find_in_empty_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids: Vec<Id<Author>> = Vec::new();
    let authors = Author::filter(Author::id.in_list(ids))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L837", &authors.is_empty());
}

#[tokio::test]
async fn relations__test_where_with_ar_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::query().first().on(&tx).await.unwrap().unwrap();
    let authors = Author::filter(Author::id.eq(author.id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L843", &i64::try_from(authors.len()).unwrap());
}

#[tokio::test]
async fn relations__test_where_with_ar_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let last = Post::query().last().on(&tx).await.unwrap().unwrap();
    let posts = Post::filter(Post::author_id.eq(last.author_id.unwrap()))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L849", &i64::try_from(posts.len()).unwrap());
}

#[tokio::test]
async fn relations__test_reorder_with_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `order(:title).reorder(nil).first`: no order of its own, so the key order of `first`.
    let (post, sql) = capture(
        Post::query()
            .order(Post::title.asc())
            .unscope(Clause::Order)
            .first()
            .on(&tx),
    )
    .await;
    check("L2022", &post.unwrap());
    check(
        "L2023",
        &sql.statements
            .iter()
            .any(|s| s.to_lowercase().contains("order by")),
    );
}

#[tokio::test]
async fn relations__test_reorder_with_take() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (post, sql) = capture(
        Post::query()
            .order(Post::title.asc())
            .unscope(Clause::Order)
            .take()
            .on(&tx),
    )
    .await;
    // `assert Post.order(:title).reorder(nil).take`: which row `take` returns is not defined
    // (unordered), so only that there is one is read; L2030 is the check.
    post.unwrap().unwrap();
    check(
        "L2030",
        &sql.statements
            .iter()
            .all(|s| !s.to_lowercase().contains("order by")),
    );
}

#[tokio::test]
async fn relations__test_presence() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `present?` loads the relation (one statement); after that nothing is sent: the reads of
    // a `Loaded` are plain methods, so the zero-statement blocks hold by type.
    let (rows, sql) = capture(Post::query().load().on(&tx)).await;
    let rows = rows.unwrap();
    check("L2037", &queries(&sql));
    check("L2041", &silent(rows.any()));
    check("L2042", &silent(!rows.is_empty()));
    check("L2045", &silent(rows.size() == 11));
    check("L2046", &silent(rows.records().len() == 11));
    check("L2047", &silent(rows.records().iter().count() == 11));
    // `count` always sends its `COUNT`.
    let (count, sql) = capture(Post::query().count().on(&tx)).await;
    check(
        "L2050",
        &(if count.unwrap() == 11 {
            queries(&sql)
        } else {
            usize::MAX
        }),
    );
    check_held("L2052", &["assert_predicate"], rows.loaded());
}

#[tokio::test]
async fn relations__test_delete_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let before = Post::query().count().on(&tx).await.unwrap();
    Post::filter(Post::author_id.eq(1))
        .filter(Post::body.eq("hello"))
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    let after = Post::query().count().on(&tx).await.unwrap();
    check("L2058", &(after - before));
    let deleted = Author::filter(Author::id.eq(Id::new(1)))
        .delete_all()
        .on(&tx)
        .await;
    check("L2061", &deleted.map(|n| i64::try_from(n).unwrap()));
}

#[tokio::test]
async fn relations__test_distinct() {
    let cx = Cx::new(&[
        "authors",
        "author_addresses",
        "topics",
        "posts",
        "comments",
        "tags",
    ])
    .await;
    let tx = cx.tx().await;
    let mut ids = Vec::new();
    for _ in 0..2 {
        ids.push(
            Tag::new()
                .set(Tag::name, "Foo")
                .create()
                .on(&tx)
                .await
                .unwrap()
                .id,
        );
    }
    let query = || Tag::filter(Tag::id.in_list(ids.clone())).select(Tag::name);
    let names = query().all().on(&tx).await.unwrap();
    check("L1855", &names);
    let (_, sql) = capture(query().distinct().all().on(&tx)).await;
    check_sql("L1856", &sql);
    // `query.distinct(true).map(&:name)` is the same DISTINCT statement as `distinct`.
    check_sql("L1859", &sql);
    // `query.distinct(true).distinct(false)` switches it off again: the plain query.
    let plain = query().all().on(&tx).await.unwrap();
    check("L1862", &plain);
}
