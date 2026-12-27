//! The merge rows of `relation_test.rb` (D118), over the `ar::assoc::r1` chain
//! `Author -> Post -> Comment -> Rating`.
//!
//! `merge` takes a `Query`, not a hash of clauses: the hash rows merge a query with the same
//! clauses (`tests/querying/where_clause_xp.rs`), and the rows about a wrong argument (`nil`,
//! `false`, `true`, an unknown key) are compile-fail (`tests/ui/relation__test_merg*.rs`).

use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::r1::{Author, Comment, Post, Rating};
use loco_orm_conformance::ar::cd::{CdAuthor, CdCategorization, CdPost, CdSpecialComment};
use loco_orm_conformance::ar::ms::{MsJoined, MsPost};
use loco_orm_conformance::grouped;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :comments, :authors, :author_addresses, :ratings, :categorizations`
/// (`relation_test.rb:12`).
const FIXTURES: &[&str] = &[
    "posts",
    "comments",
    "authors",
    "author_addresses",
    "ratings",
    "categorizations",
];

/// `relation.readonly(false)` and its merge in both directions: `readonly(false)` is
/// `readonly().writable()`, which records `Some(false)`; a merge takes the merged query's value
/// when it has one, so both directions read `false`.
#[tokio::test]
async fn relation__test_merging_readonly_false() {
    let _cx = Cx::new(FIXTURES).await;
    let relation = Post::query();
    let readonly_false = Post::query().readonly().writable();
    check(
        "L233",
        &relation
            .clone()
            .merge(readonly_false.clone())
            .readonly_value()
            .unwrap(),
    );
    check(
        "L234",
        &readonly_false.merge(relation).readonly_value().unwrap(),
    );
}

/// `authors(:david).posts.merge(Post.group("posts.id").joins(:special_comments).merge(SpecialComment
/// .joins(:ratings))).count`: posts counted per id over the STI association and its ratings.
#[tokio::test]
async fn relation__test_relation_merging_with_merged_joins_as_symbols() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = CdAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let special_comments_with_ratings = CdSpecialComment::query().joins(CdSpecialComment::ratings);
    let posts_with_special_comments_with_ratings = CdPost::query()
        .group(CdPost::id)
        .records()
        .joins(CdPost::special_comments)
        .merge_joined(special_comments_with_ratings);
    // The grouping comes with the merge; a grouped `count` is the key and the count selected.
    let counted = david
        .related(CdAuthor::posts)
        .merge(posts_with_special_comments_with_ratings)
        .select((CdPost::id, count()))
        .all()
        .on(&tx)
        .await;
    check("L240", &counted.map(grouped::map));
}

/// The same count with the ratings joined by a string (`SpecialComment.joins("LEFT OUTER JOIN ratings ON ..")`):
/// the merged relation keeps the string join.
#[tokio::test]
async fn relation__test_relation_merging_with_merged_joins_as_strings() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = CdAuthor::find(Id::new(1)).on(&tx).await.unwrap();
    let special_comments_with_ratings = CdSpecialComment::query()
        .joins_sql(r#"LEFT OUTER JOIN "ratings" ON "comments"."id" = "ratings"."comment_id""#);
    let posts_with_special_comments_with_ratings = CdPost::query()
        .group(CdPost::id)
        .records()
        .joins(CdPost::special_comments)
        .merge_joined(special_comments_with_ratings);
    let counted = david
        .related(CdAuthor::posts)
        .merge(posts_with_special_comments_with_ratings)
        .select((CdPost::id, count()))
        .all()
        .on(&tx)
        .await;
    check("L333", &counted.map(grouped::map));
}

#[tokio::test]
async fn relation__test_relation_merging_with_merged_symbol_joins_keeps_inner_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        Author::query()
            .joins(Author::posts)
            .merge_joined(Post::query().joins(Post::comments))
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    let inner: usize = sql
        .statements
        .iter()
        .map(|s| s.matches("INNER JOIN").count())
        .sum();
    check("L247", &inner);
    check("L248", &!sql.statements.iter().any(|s| s.contains("LEFT")));
}

#[tokio::test]
async fn relation__test_relation_merging_with_merged_symbol_joins_has_correct_size_and_count() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let merged = || {
        Author::query()
            .joins(Author::posts)
            .merge_joined(Post::query().joins(Post::comments))
    };
    // `Comment.where(post_id: post_ids_with_author).pluck(:id)`: one entry per comment.
    let with_author = Post::query()
        .joins(Post::author)
        .select(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let comments = Comment::filter(Comment::post_id.in_list(with_author))
        .ids()
        .on(&tx)
        .await
        .unwrap()
        .len();
    // Both sides of each assertion are the recorded number.
    check("L258#0", &comments);
    check("L258#0", &merged().count().on(&tx).await.unwrap());
    check("L259#0", &comments);
    check("L259#0", &merged().all().on(&tx).await.unwrap().len());
}

/// `Post.joins(:author, :categorizations).merge(Author.select(:id)).merge(Categorization
/// .joins(:author)).to_a`: `authors` is joined twice; the second read is aliased
/// `authors_categorizations`. A merge takes no select, so the merged one ends the chain.
#[tokio::test]
async fn relation__test_relation_merging_with_merged_symbol_joins_is_aliased() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        CdPost::query()
            .joins(CdPost::author)
            .joins(CdPost::categorizations)
            .merge_joined(CdAuthor::query())
            .merge_joined(CdCategorization::query().joins(CdCategorization::author))
            .select(CdAuthor::id)
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    let inner: usize = sql
        .statements
        .iter()
        .map(|s| s.matches("INNER JOIN").count())
        .sum();
    check("L267", &inner);
    let aliased =
        regex::Regex::new(r#"(?i)INNER\s+JOIN\s+"authors"\s+(AS\s+)?"authors_categorizations""#)
            .unwrap();
    check("L270", &sql.statements.iter().any(|s| aliased.is_match(s)));
}

/// The aliased merge answers the same rows as the posts that have an author and a categorization
/// of an author, counted and loaded.
#[tokio::test]
async fn relation__test_relation_with_merged_joins_aliased_works() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let merged = || {
        CdPost::query()
            .joins(CdPost::author)
            .joins(CdPost::categorizations)
            .merge_joined(CdAuthor::query())
            .merge_joined(CdCategorization::query().joins(CdCategorization::author))
            // The select of `.merge(Author.select(:id))`: a merge takes none.
            .select(CdAuthor::id)
    };
    // `Author.joins(:posts).pluck(:id)`, `Categorization.joins(:author).pluck(:id)` and the posts
    // that join a categorization among them.
    let author_with_posts = CdAuthor::query()
        .joins(CdAuthor::posts)
        .select(CdAuthor::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let categorizations_with_author = CdCategorization::query()
        .joins(CdCategorization::author)
        .select(CdCategorization::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let posts_with_author_and_categorizations = CdPost::query()
        .joins(CdPost::categorizations)
        .filter(CdPost::author_id.in_list(author_with_posts))
        .filter(CdCategorization::id.in_list(categorizations_with_author))
        .select(CdPost::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let counted = merged().count().on(&tx).await.unwrap();
    let loaded = merged().all().on(&tx).await.unwrap().len();
    // Both sides of each assertion are the recorded `3`: the plain query's size and the merged
    // query's count (L282) and row count (L283).
    check("L282#0", &posts_with_author_and_categorizations.len());
    check("L282#0", &counted);
    check("L283#0", &posts_with_author_and_categorizations.len());
    check("L283#0", &loaded);
}

#[tokio::test]
async fn relation__test_relation_merging_with_joins_as_join_dependency_pick_proper_parent() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::new()
        .set(Post::title, "haha")
        .set(Post::body, "huhu")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let comment = Comment::new()
        .set(Comment::post_id, post.id)
        .set(Comment::body, "hu")
        .create()
        .on(&tx)
        .await
        .unwrap();
    for _ in 0..3 {
        Rating::new()
            .set(Rating::comment_id, Some(comment.id))
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let relation = Post::query()
        .joins(Post::comments)
        .merge_joined(Comment::query().joins(Comment::ratings))
        .filter(Post::id.eq(post.id));
    check(
        "L293",
        &relation.select(Post::id).all().on(&tx).await.unwrap().len(),
    );
}

#[tokio::test]
async fn relation__test_relation_merging_keeps_joining_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let authors = || Author::filter(Author::id.eq(Id::new(1)));
    let posts = || Post::query().joins(Post::author).merge_joined(authors());
    let comments = || Comment::query().joins(Comment::post).merge_joined(posts());
    let ratings = Rating::query()
        .joins(Rating::comment)
        .merge_joined(comments());
    check("L342", &ratings.count().on(&tx).await.unwrap());
}

/// `Post.where(id: []).load` (`assert_queries_count(0)`): an empty `IN` sends nothing.
#[tokio::test]
async fn relation__test_no_queries_on_empty_in() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let (rows, sql) = capture(Post::filter(Post::id.in_list(none)).all().on(&tx)).await;
    check("L458", &(sql.statements.len() + rows.unwrap().len()));
}

/// `Post.where(id: []).pick(Arel.sql("id"))`: `nil`, no statement.
#[tokio::test]
async fn relation__test_no_queries_when_using_pick_with_non_aggregate_expression_and_empty_in() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let (picked, sql) = capture(
        Post::filter(Post::id.in_list(none))
            .pick(raw_expr::<i64>("id"))
            .on(&tx),
    )
    .await;
    check("L464", &sql.statements.len());
    check("L464/0:assert_nil", &picked.unwrap());
}

/// `pick(Arel.sql("id"), Arel.sql("LENGTH(title)"))`: two expressions, still `nil` and no statement.
#[tokio::test]
async fn relation__test_no_queries_when_using_pick_with_any_non_aggregate_expression_and_empty_in()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let (picked, sql) = capture(
        Post::filter(Post::id.in_list(none))
            .pick((raw_expr::<i64>("id"), raw_expr::<i64>("LENGTH(title)")))
            .on(&tx),
    )
    .await;
    check("L470", &sql.statements.len());
    check("L470/0:assert_nil", &picked.unwrap());
}

/// `pick(Arel.sql("COUNT(*)"))` over an empty `IN`: an aggregate still runs (one statement) and
/// is `0`.
#[tokio::test]
async fn relation__test_runs_queries_when_using_pick_with_aggregate_expression_despite_empty_in() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let (picked, sql) = capture(
        Post::filter(Post::id.in_list(none))
            .pick(raw_expr::<i64>("COUNT(*)"))
            .on(&tx),
    )
    .await;
    check("L476/0:assert_equal", &picked.unwrap());
    check("L476", &sql.statements.len());
}

/// `Post.where(id: []).exists?(123)`: no statement.
#[tokio::test]
async fn relation__test_no_queries_on_empty_relation_exists() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let (found, sql) = capture(
        Post::filter(Post::id.in_list(none))
            .contains(Id::<Post>::new(123))
            .on(&tx),
    )
    .await;
    check(
        "L488",
        &(sql.statements.len() + usize::from(found.unwrap())),
    );
}

/// `Post.all.exists?(id: [])`: no statement.
#[tokio::test]
async fn relation__test_no_queries_on_empty_condition_exists() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let (found, sql) = capture(
        Post::query()
            .filter(Post::id.in_list(none))
            .exists()
            .on(&tx),
    )
    .await;
    check(
        "L494",
        &(sql.statements.len() + usize::from(found.unwrap())),
    );
}

/// `Post.select(:join).from(Post.select("id as join"))`: the derived table has a column
/// (`joins`) the model has not; `from_query` keeps the model's columns (`from-derived-columns`).
#[tokio::test]
async fn relation__test_select_quotes_when_using_from_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The derived table `subquery` carries `joins`, a column the posts do not have.
    let mut selected: Vec<i64> =
        Query::<MsJoined>::derived(MsPost::query().select(MsPost::id.as_(MsJoined::join_id)))
            .select(MsJoined::join_id)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .iter()
            .map(|id| *id.get())
            .collect();
    selected.sort_unstable();
    // `Post.pluck(:id).sort`, the other side.
    let mut ids: Vec<i64> = MsPost::query()
        .pluck(MsPost::id)
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|id| *id.get())
        .collect();
    ids.sort_unstable();
    check("L314#0", &ids);
    check("L314#0", &selected);
}

/// `Post.where(id: []).unscope(where: :id).load` (`assert_queries_count(1)`): the `IN ()` is gone
/// with the column's conditions, so the load is one plain `SELECT`.
#[tokio::test]
async fn relation__test_can_unscope_empty_in() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let none: [Id<Post>; 0] = [];
    let (rows, sql) = capture(
        Post::filter(Post::id.in_list(none))
            .unscope(Post::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L482", &sql.statements.len());
    rows.unwrap_or_else(|e| panic!("load failed: {e}"));
}
