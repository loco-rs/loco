//! `relation/with_test.rb` (unit RQ, D196): common table expressions. Rails' `with(name: relation)`
//! plus `from("name AS posts")` is a `Query::<Cte>::cte(select)` read as its own table; `includes`
//! beside the model's own table is `with_cte` and a `join_on`. The unread columns of a post
//! (a CTE of `SELECT *`) are not carried: a common table here has the columns the test reads.

use loco_orm_conformance::ar::rq::*;
use loco_orm_conformance::oracle::check_match;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["comments", "posts", "companies"];

fn raw(ids: &[Id<RqPost>]) -> Vec<i64> {
    ids.iter().map(|id| *id.get()).collect()
}

/// `Post.where("legacy_comments_count > 0")` as the common table `posts_with_comments`.
fn posts_with_comments() -> Query<RqPostsWithComments, RqPostsWithComments, ()> {
    Query::<RqPostsWithComments>::cte(RqPost::filter(RqPost::legacy_comments_count.gt(0)).select((
        RqPost::id,
        RqPost::tags_count,
        RqPost::legacy_comments_count,
    )))
}

/// `Post.where("tags_count > 0")` as the common table `posts_with_tags`.
fn posts_with_tags() -> Query<RqPostsWithTags, RqPostsWithTags, ()> {
    RqPost::with_tags_cte()
}

#[tokio::test]
async fn relation__with__test_with_when_hash_is_passed_as_an_argument() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = posts_with_comments()
        .order(RqPostsWithComments::id.asc())
        .select(RqPostsWithComments::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L26", &raw(&ids));
}

#[tokio::test]
async fn relation__with__test_with_when_hash_with_multiple_elements_of_different_type_is_passed_as_an_argument(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // posts_with_tags -> posts_with_tags_and_truthy (`WHERE 1=1`) -> posts_with_tags_and_comments
    // (`tags_count > 0`) -> posts_with_tags_and_multiple_comments (`legacy_comments_count > 1`):
    // each table is read from the one before it.
    let truthy = Query::<RqPostsWithTagsAndTruthy>::cte(posts_with_tags().select((
        RqPostsWithTags::id,
        RqPostsWithTags::tags_count,
        RqPostsWithTags::legacy_comments_count,
    )));
    let with_comments = Query::<RqPostsWithTagsAndComments>::cte(
        truthy
            .filter(RqPostsWithTagsAndTruthy::tags_count.gt(0))
            .select((
                RqPostsWithTagsAndTruthy::id,
                RqPostsWithTagsAndTruthy::tags_count,
                RqPostsWithTagsAndTruthy::legacy_comments_count,
            )),
    );
    let multiple = Query::<RqPostsWithTagsAndMultipleComments>::cte(
        with_comments
            .filter(RqPostsWithTagsAndComments::legacy_comments_count.gt(1))
            .select((
                RqPostsWithTagsAndComments::id,
                RqPostsWithTagsAndComments::tags_count,
                RqPostsWithTagsAndComments::legacy_comments_count,
            )),
    );
    let ids = multiple
        .order(RqPostsWithTagsAndMultipleComments::id.asc())
        .select(RqPostsWithTagsAndMultipleComments::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L38", &raw(&ids));
}

#[tokio::test]
async fn relation__with__test_multiple_with_calls() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `.with(posts_with_tags: ..).from("posts_with_tags_and_comments AS posts").with(
    // posts_with_tags_and_comments: SELECT * FROM posts_with_tags WHERE legacy_comments_count > 0)`.
    let both = Query::<RqPostsWithTagsAndComments>::cte(
        posts_with_tags()
            .filter(RqPostsWithTags::legacy_comments_count.gt(0))
            .select((
                RqPostsWithTags::id,
                RqPostsWithTags::tags_count,
                RqPostsWithTags::legacy_comments_count,
            )),
    );
    let ids = both
        .order(RqPostsWithTagsAndComments::id.asc())
        .select(RqPostsWithTagsAndComments::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L53", &raw(&ids));
}

#[tokio::test]
async fn relation__with__test_multiple_duplicate_with_calls() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `.with(posts_with_tags: q, one_more_posts_with_tags: q).with(posts_with_tags: q)`: the
    // repeated name is one definition; the extra table is defined and not read.
    let one_more =
        Query::<RqOneMoreWithTags>::cte(RqPost::filter(RqPost::tags_count.gt(0)).select((
            RqPost::id,
            RqPost::tags_count,
            RqPost::legacy_comments_count,
        )));
    let relation = posts_with_tags()
        .with_cte(&one_more)
        .with_cte(&posts_with_tags());
    let ids = relation
        .order(RqPostsWithTags::id.asc())
        .select(RqPostsWithTags::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L63", &raw(&ids));
}

#[tokio::test]
async fn relation__with__test_count_after_with_call() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.with(posts_with_comments: ..)`: the table is defined, the count reads `posts`.
    let relation = RqPost::query().with_cte(&posts_with_comments());
    check("L69", &relation.clone().count().on(&tx).await);
    check("L70", &posts_with_comments().count().on(&tx).await);
    // `joins("JOIN posts_with_comments ON posts_with_comments.id = posts.id")`.
    let joined = relation
        .join_on::<RqPostsWithComments, _, _>(RqPostsWithComments::id.eq(RqPost::id))
        .count()
        .on(&tx)
        .await;
    check("L71", &joined);
}

#[tokio::test]
async fn relation__with__test_with_when_called_from_active_record_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = RqPost::with_tags_cte()
        .order(RqPostsWithTags::id.asc())
        .select(RqPostsWithTags::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L75", &raw(&ids));
}

#[tokio::test]
async fn relation__with__test_with_when_passing_arrays() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Three selects under one name are a `UNION ALL`: a post in two of them is listed twice.
    let rows = |q: Query<RqPost, RqPost, ()>| {
        q.select((
            RqPost::id,
            RqPost::tags_count,
            RqPost::legacy_comments_count,
        ))
    };
    let all = Query::<RqPostsSpecialOrTagsOrComments>::cte(
        rows(RqPost::filter(RqPost::type_.eq("SpecialPost")))
            .union_all(rows(RqPost::filter(RqPost::tags_count.gt(0))))
            .union_all(rows(RqPost::filter(RqPost::legacy_comments_count.gt(0)))),
    );
    let ids = all
        .order(RqPostsSpecialOrTagsOrComments::id.asc())
        .select(RqPostsSpecialOrTagsOrComments::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L92", &raw(&ids));
}

#[tokio::test]
async fn relation__with__test_with_when_passing_single_item_array() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let one = Query::<RqPostsSpecialOrTagsOrComments>::cte(
        RqPost::filter(RqPost::type_.eq("SpecialPost")).select((
            RqPost::id,
            RqPost::tags_count,
            RqPost::legacy_comments_count,
        )),
    );
    let ids = one
        .order(RqPostsSpecialOrTagsOrComments::id.asc())
        .select(RqPostsSpecialOrTagsOrComments::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L100", &raw(&ids));
}

#[tokio::test]
async fn relation__with__test_with_recursive() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Company.with_recursive(top_companies_and_children: [Company.where(firm_id: nil),
    // Company.joins("JOIN top_companies_and_children ON companies.firm_id = ...id")])`.
    let relation = Query::<RqTopCompaniesAndChildren>::recursive_cte(
        RqCompany::filter(RqCompany::firm_id.is_null()).select((RqCompany::id, RqCompany::firm_id)),
        |walk| {
            walk.join_on::<RqCompany, _, _>(RqCompany::firm_id.eq(RqTopCompaniesAndChildren::id))
                .select((RqCompany::id, RqCompany::firm_id))
        },
    );
    let ids = relation
        .clone()
        .order(RqTopCompaniesAndChildren::id.asc())
        .select(RqTopCompaniesAndChildren::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L115", &ids.iter().map(|id| *id.get()).collect::<Vec<_>>());
    let sql = Sql::of(&relation, cx.db().dialect());
    check_match("L116", sql.only(), "WITH RECURSIVE");
}

#[tokio::test]
async fn relation__with__test_with_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.with(commented_posts: Comment.select(:post_id).distinct).joins(:commented_posts)`.
    let commented =
        Query::<RqCommentedPosts>::cte(RqComment::query().distinct().select(RqComment::post_id));
    let ids = RqPost::query()
        .with_cte(&commented)
        .join_on::<RqCommentedPosts, _, _>(RqCommentedPosts::post_id.eq(RqPost::id))
        .order(RqPost::id.asc())
        .select(RqPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L124", &raw(&ids));
}

#[tokio::test]
async fn relation__with__test_with_left_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let commented =
        Query::<RqCommentedPosts>::cte(RqComment::query().distinct().select(RqComment::post_id));
    // `.left_outer_joins(:commented_posts).select("posts.*, commented_posts.post_id as has_comments")`.
    let records = RqPost::query()
        .with_cte(&commented)
        .left_join_on::<RqCommentedPosts, _, _>(RqCommentedPosts::post_id.eq(RqPost::id))
        .order(RqPost::id.asc())
        .select((RqPost::id, RqCommentedPosts::post_id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    // Every post is loaded (a left join), and the ones with a comment carry `has_comments`.
    check("L136", &i64::try_from(records.len()).unwrap());
    let with_comments: Vec<i64> = records
        .iter()
        .filter(|(_, has_comments)| has_comments.is_some())
        .map(|(id, _)| *id.get())
        .collect();
    check("L137", &with_comments);
}

/// `Post.with(posts_with_comments: ..).unscope(:with)`: the common table is gone from the
/// statement and the count is the plain `COUNT(*)`. Rails reads `relation.values[:with]`
/// (L163, L165); the typed query has no such hash, so the same two facts are read off the
/// statement the count sends.
#[tokio::test]
async fn relation__with__test_unscoping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let relation = RqPost::query().with_cte(&posts_with_comments());
    let (_, with) = capture(relation.clone().count().on(&tx)).await;
    check("L163", &with.only().contains("posts_with_comments"));
    let relation = relation.unscope(Clause::With);
    // `assert_equal Post.count, relation.count`: both counts are sent.
    let (count, without) = Box::pin(capture(async {
        RqPost::query().count().on(&tx).await?;
        let count = relation.count().on(&tx).await?;
        Ok::<_, loco_orm::Error>(count)
    }))
    .await;
    check(
        "L165",
        &Option::<bool>::None.or_else(|| without.nth(1).only().contains("WITH").then_some(true)),
    );
    check("L166", &count.unwrap());
    check_sql("L166", &without);
}
