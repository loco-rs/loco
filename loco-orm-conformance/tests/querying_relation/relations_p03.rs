//! `relations_test.rb`: rows whose SQL string is only incidental (`group("salary")`,
//! `order("comments.id")`, `where("id is not null")`), spelled with typed columns
//! (unit EA, D691; PLAN §5.2: a test that merely uses a string condition is not R03).

use loco_orm::sql::count_of;
use loco_orm_conformance::ar::assoc::r3::{RAuthor, RPost};
use loco_orm_conformance::models::{Developer, Post};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, ... :cars, :minivans, :cpk_orders` (`relations_test.rb:36`).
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

#[tokio::test]
async fn relations__test_finding_with_group() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Developer.group("salary").select("salary")`.
    let salaries = Developer::query()
        .group(Developer::salary)
        .select(Developer::salary)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L536", &salaries.len());
    let mut distinct = salaries;
    distinct.sort();
    distinct.dedup();
    check("L537", &distinct.len());
}

#[tokio::test]
async fn relations__test_joins_with_select() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.joins(:author).select("id", "authors.author_address_id").order("posts.id").limit(3)`.
    let rows = RPost::query()
        .joins(RPost::author)
        .select((RPost::id, RAuthor::author_address_id))
        .order(RPost::id.asc())
        .limit(3)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ids: Vec<_> = rows.iter().map(|(id, _)| *id).collect();
    check("L2273", &ids);
    let addresses: Vec<_> = rows.iter().map(|(_, address)| *address).collect();
    check("L2274", &addresses);
}

#[tokio::test]
async fn relations__test_count_complex_chained_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.select("comments_count").where("id is not null").group("author_id")
    // .where("legacy_comments_count > 0").count`: `comments_count` is `legacy_comments_count`,
    // and `count` counts the selected column.
    let counts = Post::query()
        .filter(Post::id.is_not_null())
        .filter(Post::legacy_comments_count.gt(0))
        .group(Post::author_id)
        .select((Post::author_id, count_of(Post::legacy_comments_count)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    let counts: std::collections::BTreeMap<String, i64> = counts
        .into_iter()
        .map(|(k, n)| (k.unwrap().to_string(), n))
        .collect();
    check("L1170", &loco_orm::Json(counts));
}

#[tokio::test]
async fn relations__test_size_with_eager_loading_and_custom_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.includes(:comments).order("comments.id")`: the order references the
    // included table, so it is an eager join.
    let posts = || {
        RPost::query()
            .includes(RPost::comments)
            .order(loco_orm::sql::raw_expr::<i64>("comments.id"))
    };
    let (size, sql) = capture(posts().size().on(&tx)).await;
    check("L1085", &sql.statements.len());
    check("L1085/0:assert_equal", &size.unwrap());
    let (rows, sql) = capture(posts().load().on(&tx)).await;
    check("L1086", &sql.statements.len());
    check("L1086/0:assert_equal", &rows.unwrap().size());
}

#[tokio::test]
async fn relations__test_size_with_eager_loading_and_custom_order_and_distinct() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = || {
        RPost::query()
            .includes(RPost::comments)
            .order(loco_orm::sql::raw_expr::<i64>("comments.id"))
            .distinct()
    };
    let (size, sql) = capture(posts().size().on(&tx)).await;
    check("L1097", &sql.statements.len());
    check("L1097/0:assert_equal", &size.unwrap());
    let (rows, sql) = capture(posts().load().on(&tx)).await;
    check("L1098", &sql.statements.len());
    check("L1098/0:assert_equal", &rows.unwrap().size());
}

#[tokio::test]
async fn relations__test_find_with_preloaded_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.preload(:comments).order("posts.id")`: one query for posts, one per association.
    for key in ["L634", "L639"] {
        let (posts, sql) = capture(
            RPost::query()
                .includes(RPost::comments)
                .order(RPost::id.asc())
                .all()
                .on(&tx),
        )
        .await;
        check(key, &sql.statements.len());
        posts.unwrap().first().unwrap().comments().first().unwrap();
    }

    for key in ["L644", "L649"] {
        let (posts, sql) = capture(
            RPost::query()
                .includes(RPost::author)
                .order(RPost::id.asc())
                .all()
                .on(&tx),
        )
        .await;
        check(key, &sql.statements.len());
        posts.unwrap().first().unwrap().author().unwrap();
    }

    let (posts, sql) = capture(
        RPost::query()
            .includes(RPost::author)
            .includes(RPost::comments)
            .order(RPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L654", &sql.statements.len());
    let posts = posts.unwrap();
    let first = posts.first().unwrap();
    first.author().unwrap();
    first.comments().first().unwrap();
}

#[tokio::test]
async fn relations__test_find_with_included_associations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes` with an order on the owner table only is a preload: two queries.
    let (posts, sql) = capture(
        RPost::query()
            .includes(RPost::comments)
            .order(RPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L676", &sql.statements.len());
    posts.unwrap().first().unwrap().comments().first().unwrap();

    let (posts, sql) = capture(
        RPost::query()
            .includes(RPost::comments)
            .order(RPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L681", &sql.statements.len());
    posts.unwrap().first().unwrap().comments().first().unwrap();

    let (posts, sql) = capture(
        RPost::query()
            .includes(RPost::author)
            .order(RPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L686", &sql.statements.len());
    posts.unwrap().first().unwrap().author().unwrap();

    let (posts, sql) = capture(
        RPost::query()
            .includes(RPost::author)
            .includes(RPost::comments)
            .order(RPost::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    check("L691", &sql.statements.len());
    let posts = posts.unwrap();
    let first = posts.first().unwrap();
    first.author().unwrap();
    first.comments().first().unwrap();
}
