//! `associations/left_outer_join_association_test.rb`: the merge rows (D118) and the join rows (D195).

use loco_orm_conformance::ar::assoc::r1::{Author as MergeAuthor, Comment, Post as MergePost};
use loco_orm_conformance::ar::ij;
use loco_orm_conformance::ar::ij::{Author, Post};
use loco_orm_conformance::prelude::*;

/// `fixtures :authors, :author_addresses, :essays, :posts, :comments, :ratings,
/// :categorizations, :people` (`left_outer_join_association_test.rb:16`).
const FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "essays",
    "posts",
    "comments",
    "ratings",
    "categorizations",
    "people",
];

#[tokio::test]
async fn associations__left_outer_join_association__test_merging_multiple_left_joins_from_different_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let comments_with_ratings = || Comment::query().left_joins(Comment::ratings);
    let posts = || {
        MergePost::query()
            .left_joins(MergePost::comments)
            .merge_joined(comments_with_ratings())
    };
    let inner = MergeAuthor::query()
        .joins(MergeAuthor::posts)
        .merge_joined(posts());
    check("L21", &inner.count().on(&tx).await.unwrap());
    let outer = MergeAuthor::query()
        .left_joins(MergeAuthor::posts)
        .merge_joined(posts());
    check("L24", &outer.count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__left_outer_join_association__test_merging_left_joins_should_be_left_joins() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.no_comments` is `left_joins(:comments).where(comments: { id: nil })`.
    let no_comments = MergePost::query()
        .left_joins(MergePost::comments)
        .filter(Comment::id.is_null());
    let merged = MergeAuthor::query()
        .left_joins(MergeAuthor::posts)
        .merge_joined(no_comments);
    check("L48", &merged.count().on(&tx).await.unwrap());
}

/// `Author.left_outer_joins(:thinking_posts, :welcome_posts).first`: the second read of `posts`
/// is the alias `welcome_posts_authors`, and each filtered relation's condition is in its own `ON`.
#[tokio::test]
async fn associations__left_outer_join_association__test_construct_finder_sql_applies_aliases_tables_on_association_conditions(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = Author::query()
        .left_joins(Author::thinking_posts)
        .left_join_alias::<ij::WelcomePostsAuthors, _, _>(Author::welcome_posts)
        .order(Author::id)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L29", &david);
}

/// `Person.left_outer_joins(agents: { agents: :agents }).left_outer_joins(agents: { agents: {
/// primary_contact: :agents } })`: the shared prefix is joined once, the fifth `people` read is
/// `agents_people_4`.
#[tokio::test]
async fn associations__left_outer_join_association__test_construct_finder_sql_does_not_table_name_collide_on_duplicate_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        ij::Person::query()
            .left_join_alias::<ij::AgentsPeople, _, _>(ij::Person::agents)
            .left_join_alias_from::<ij::AgentsPeople, ij::AgentsPeople2, _, _>(ij::Person::agents)
            .left_join_alias_from::<ij::AgentsPeople2, ij::AgentsPeople3, _, _>(ij::Person::agents)
            .left_join_alias_from::<ij::AgentsPeople2, ij::PrimaryContactsPeople, _, _>(
                ij::Person::primary_contact,
            )
            .left_join_alias_from::<ij::PrimaryContactsPeople, ij::AgentsPeople4, _, _>(
                ij::Person::agents,
            )
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    check_sql("L33", &sql);
    let named = sql.statements.iter().any(|s| s.contains("agents_people_4"));
    check("L33/0:assert", &named);
}

/// `Post.left_outer_joins(:comments)`: one row per comment, and a post with none still once.
#[tokio::test]
async fn associations__left_outer_join_association__test_left_outer_joins_count_is_same_as_size_of_loaded_results(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Rails asserts the size; the trace marks this statement volatile.
    let rows = Post::query().left_joins(Post::comments).all().on(&tx).await;
    check("L43", &rows.unwrap().len());
    let (count, sql) = capture(Post::query().left_joins(Post::comments).count().on(&tx)).await;
    check("L44", &count.unwrap());
    check_sql("L44", &sql);
}

/// `Post.left_outer_joins(:comments).to_sql` is `Post.left_joins(:comments).to_sql`: loco-orm has
/// one verb, `left_joins`, so the text is compared with the one Rails rendered.
#[tokio::test]
async fn associations__left_outer_join_association__test_left_joins_aliases_left_outer_joins() {
    let cx = Cx::new(FIXTURES).await;
    let sql = Sql::of(&Post::query().left_joins(Post::comments), cx.db().dialect());
    check_relation_sql("L52", &sql);
}

/// `all_post_ids & Post.left_outer_joins(:comments).pluck(:id)`: every post id is read through the
/// join (the intersection keeps the first operand's order, so the comparison is a set).
#[tokio::test]
async fn associations__left_outer_join_association__test_left_outer_joins_return_has_value_for_every_comment(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all_ids = Post::query().order(Post::id).ids().on(&tx).await.unwrap();
    let joined = Post::query()
        .left_joins(Post::comments)
        .order(Post::id)
        .ids()
        .on(&tx)
        .await
        .unwrap();
    let present: Vec<_> = all_ids.iter().filter(|id| joined.contains(id)).collect();
    check_unordered("L57", &present);
}

/// `Author.left_outer_joins(:posts).to_a` sends a `LEFT OUTER JOIN`.
#[tokio::test]
async fn associations__left_outer_join_association__test_left_outer_joins_actually_does_a_left_outer_join(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(Author::query().left_joins(Author::posts).all().on(&tx)).await;
    rows.unwrap();
    check_sql("L62", &sql);
    check(
        "L62",
        &sql.statements.iter().any(|s| s.contains("LEFT OUTER JOIN")),
    );
}

/// `Author.joins(:posts).left_outer_joins(:posts)`: the association is joined once, as the inner
/// join it was first.
#[tokio::test]
async fn associations__left_outer_join_association__test_left_outer_joins_is_deduped_when_same_association_is_joined(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        Author::query()
            .joins(Author::posts)
            .left_joins(Author::posts)
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    check_sql("L67", &sql);
    check(
        "L67",
        &sql.statements
            .iter()
            .any(|s| s.to_uppercase().contains("INNER JOIN")),
    );
    check(
        "L68",
        &sql.statements
            .iter()
            .all(|s| !s.contains("LEFT OUTER JOIN") && !s.contains("LEFT OUTER JOIN")),
    );
}

/// `Author.left_outer_joins(:essays)`: the polymorphic `writer_type` test is in the `ON`, and the
/// statement has no `WHERE`.
#[tokio::test]
async fn associations__left_outer_join_association__test_join_conditions_added_to_join_clause() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        ij::Author::query()
            .left_joins(ij::Author::essays)
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    // Rails writes the `writer_type` test before the key in the `ON`; the order differs.
    check(
        "L100",
        // `/writer_type.*?=.*?(Author|\?|\$1|:a1)/i`
        &sql.statements.iter().any(|s| {
            let test = s.find("writer_type").and_then(|at| {
                let rest = &s[at..];
                rest.find('=').map(|eq| &rest[eq..])
            });
            test.is_some_and(|t| ["Author", "?", "$1"].iter().any(|v| t.contains(v)))
        }),
    );
    check(
        "L101",
        &sql.statements
            .iter()
            .all(|s| !s.to_uppercase().contains("WHERE")),
    );
}

/// `Friendship.left_outer_joins(:friend_favorite_reference_job, :follower_favorite_reference_job)`:
/// both `has_one .. through` chains are in the statement, the second under aliases.
#[tokio::test]
async fn associations__left_outer_join_association__test_left_outer_joins_includes_all_nested_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (rows, sql) = capture(
        ij::Friendship::query()
            .left_joins(ij::Friendship::friend_favorite_reference_job)
            .left_joins(ij::Friendship::follower_favorite_reference_job)
            .all()
            .on(&tx),
    )
    .await;
    rows.unwrap();
    // Rails writes the `favorite` test before the key in the `ON`; the order differs.
    check(
        "L130/0:assert",
        &sql.statements
            .iter()
            .any(|s| s.contains("\"friendships\".\"friend_id\"")),
    );
    check(
        "L131/0:assert",
        &sql.statements
            .iter()
            .any(|s| s.contains("\"friendships\".\"follower_id\"")),
    );
}

/// `Post.left_outer_joins(:special_comments).where(id: posts(:sti_comments).id)`: the join matches
/// `SpecialComment` and its subclasses only, so a `comments.type` of `Comment` finds nothing.
#[tokio::test]
async fn associations__left_outer_join_association__test_find_with_sti_join() {
    use loco_orm_conformance::ar::assoc::t3::{Post as StiPost, SpecialComment, WhichComment};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let scope = || {
        StiPost::query()
            .left_joins(StiPost::special_comments)
            .filter(StiPost::id.eq(Id::<StiPost>::new(4)))
    };
    macro_rules! row {
        ($inner:literal, $kind:expr, $value:expr) => {{
            // Rails writes the STI type test last in the `ON`, after the key; the order differs.
            let found = scope()
                .filter(SpecialComment::type_.eq($kind))
                .exists()
                .on(&tx)
                .await;
            check($inner, &$value(found.unwrap()));
        }};
    }
    row!("L108/1:assert", WhichComment::Comment, |f: bool| !f);
    row!("L109/1:refute", WhichComment::SpecialComment, |f: bool| !f);
    row!(
        "L110/1:refute",
        WhichComment::SubSpecialComment,
        |f: bool| !f
    );
}

/// `Author.left_outer_joins(:posts).joins(arel_join).count`, `arel_join` being `LEFT OUTER JOIN
/// comments ON comments.post_id = posts.id`: the typed condition join (D575).
#[tokio::test]
async fn associations__left_outer_join_association__test_left_outer_joins_with_arel_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let q = Author::query()
        .left_joins(Author::posts)
        .left_join_on::<ij::Comment, _, _>(ij::Comment::post_id.eq(Post::id));
    let (count, sql) = capture(q.count().on(&tx)).await;
    check("L95", &count.unwrap());
    check_sql("L95", &sql);
}

/// `Author.left_outer_joins(:posts).joins("LEFT OUTER JOIN comments ON comments.post_id =
/// posts.id").count`: the string is a left join of `comments` on the posts key, typed as
/// `left_join_on` (D840).
#[tokio::test]
async fn associations__left_outer_join_association__test_left_outer_joins_with_string_join() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let count = Author::query()
        .left_joins(Author::posts)
        .left_join_on::<ij::Comment, _, _>(ij::Comment::post_id.eq(Post::id))
        .count()
        .on(&tx)
        .await
        .unwrap();
    check("L86", &count);
}
