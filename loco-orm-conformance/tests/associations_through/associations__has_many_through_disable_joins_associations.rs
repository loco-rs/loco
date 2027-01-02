//! `associations/has_many_through_disable_joins_associations_test.rb` (unit DJ, D231).
//!
//! `disable_joins` reads a `through` relation one statement per link (`query/disabled.rs`). A
//! Rails relation builds its `disable_joins` scope eagerly (the link ids are plucked when the
//! relation is made), loco-orm's `related(..)` is a value and sends nothing until a terminal
//! method runs. A block that Rails counted as `assert_queries_count(n) { rel.to_a }` is one
//! terminal call here and is checked with all its statements. The two `empty` rows split the
//! plucks from the load as Rails did (statements before the final read, then the read).
use crate::common::relation;
use loco_orm_conformance::ar::dj::{
    Author, Comment, CommentPlain, CpkAuthor, CpkBook, CpkOrder, Member, MemberType, Post, Rating,
};
use loco_orm_conformance::oracle::{unchecked, Dialect};
use loco_orm_conformance::prelude::*;

/// `fixtures :posts, :authors, :comments, :pirates, :author_addresses`
/// (`has_many_through_disable_joins_associations_test.rb:25`).
const FIXTURES: &[&str] = &[
    "posts",
    "authors",
    "comments",
    "pirates",
    "author_addresses",
];

/// The records `setup` makes (`has_many_through_disable_joins_associations_test.rb:27`).
#[allow(dead_code)]
struct World {
    author: Author,
    post: Post,
    post2: Post,
    member: Member,
    member2: Member,
    rating1: Rating,
    rating2: Rating,
}

async fn setup(tx: &Transaction<'_>) -> World {
    let author = Author::find(2).on(tx).await.unwrap();
    let post = Post::new()
        .set(Post::author_id, author.id)
        .set(Post::title, "title")
        .set(Post::body, "body")
        .create()
        .on(tx)
        .await
        .unwrap();
    let member_type = MemberType::new()
        .set(MemberType::name, "club")
        .create()
        .on(tx)
        .await
        .unwrap();
    let member = Member::new()
        .set(Member::member_type_id, member_type.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    let comment = Comment::new()
        .set(Comment::post_id, post.id)
        .set(Comment::body, "text")
        .set(Comment::origin, member.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    let post2 = Post::new()
        .set(Post::author_id, author.id)
        .set(Post::title, "title")
        .set(Post::body, "body")
        .create()
        .on(tx)
        .await
        .unwrap();
    let member2 = Member::new()
        .set(Member::member_type_id, member_type.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    Comment::new()
        .set(Comment::post_id, post2.id)
        .set(Comment::body, "text")
        .set(Comment::origin, member2.id)
        .create()
        .on(tx)
        .await
        .unwrap();
    let rating1 = Rating::new()
        .set(Rating::comment_id, Some(Id::new(*comment.id.get())))
        .set(Rating::value, 8)
        .create()
        .on(tx)
        .await
        .unwrap();
    let rating2 = Rating::new()
        .set(Rating::comment_id, Some(Id::new(*comment.id.get())))
        .set(Rating::value, 9)
        .create()
        .on(tx)
        .await
        .unwrap();
    World {
        author,
        post,
        post2,
        member,
        member2,
        rating1,
        rating2,
    }
}

/// `check_sql` of the window.
#[track_caller]
fn csql(key: &str, sql: &Sql) {
    check_sql(key, sql);
}

/// `assert_queries_count(n) { .. }`: how many statements the block sent, and which.
#[track_caller]
fn queries(key: &str, sql: &Sql) {
    check(key, &sql.statements.len());
    check(&format!("{key}/1:assert_equal"), &sql.statements.len());
    csql(key, sql);
}

/// `queries` for the first window of a test: it also holds the inserts of `setup`, whose times differ on every run, so
/// only the number of statements, which is what Rails asserts, is compared.
#[track_caller]
fn queries_count(key: &str, sql: &Sql) {
    check(key, &sql.statements.len());
    check(&format!("{key}/1:assert_equal"), &sql.statements.len());
}

/// `queries` for a block after a fixture read: only the block's statements are compared.
#[track_caller]
fn queries_tail(key: &str, sql: &Sql) {
    check(key, &sql.statements.len());
    check(&format!("{key}/1:assert_equal"), &sql.statements.len());
    check_sql_tail(key, sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_counting_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    check(
        "L40",
        &w.author
            .related(Author::no_joins_comments)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let (read, sql) = capture(w.author.related(Author::no_joins_comments).count().on(&tx)).await;
    read.unwrap();
    queries("L41", &sql);
    let (n, sql) = capture(w.author.related(Author::comments).count().on(&tx)).await;
    check("L40#0", &n.unwrap());
    queries("L42", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_counting_on_disable_joins_through_using_custom_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    check(
        "L46",
        &w.author
            .related(Author::no_joins_comments_with_foreign_key)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let (read, sql) = capture(
        w.author
            .related(Author::no_joins_comments_with_foreign_key)
            .count()
            .on(&tx),
    )
    .await;
    read.unwrap();
    queries("L47", &sql);
    let (other, sql) = capture(
        w.author
            .related(Author::comments_with_foreign_key)
            .count()
            .on(&tx),
    )
    .await;
    check("L46#0", &other.unwrap());
    queries("L48", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_pluck_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let pluck = |rows: Vec<Id<CommentPlain>>| {
        let mut ids: Vec<i64> = rows.iter().map(|i| *i.get()).collect();
        ids.sort_unstable();
        ids
    };
    let (rows, sql) = capture(
        w.author
            .related(Author::no_joins_comments)
            .select(CommentPlain::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L52", &pluck(rows.unwrap()));
    queries("L53", &sql);
    let (other, sql) = capture(
        w.author
            .related(Author::comments)
            .select(CommentPlain::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L52#0", &pluck(other.unwrap()));
    queries("L54", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_pluck_on_disable_joins_through_using_custom_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let pluck = |rows: Vec<Id<CommentPlain>>| {
        let mut ids: Vec<i64> = rows.iter().map(|i| *i.get()).collect();
        ids.sort_unstable();
        ids
    };
    let q = w
        .author
        .related(Author::no_joins_comments_with_foreign_key)
        .select(CommentPlain::id);
    let (rows, sql) = capture(q.all().on(&tx)).await;
    check("L58", &pluck(rows.unwrap()));
    queries("L59", &sql);
    let (other, sql) = capture(
        w.author
            .related(Author::comments_with_foreign_key)
            .select(CommentPlain::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L58#0", &pluck(other.unwrap()));
    queries("L60", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_fetching_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let first = w
        .author
        .related(Author::no_joins_comments)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L64", first.id.get());
    let (read, sql) = capture(w.author.related(Author::no_joins_comments).first().on(&tx)).await;
    read.unwrap();
    queries("L65", &sql);
    let (other, sql) = capture(w.author.related(Author::comments).first().on(&tx)).await;
    check("L64#0", &other.unwrap().unwrap().id);
    queries("L66", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_fetching_on_disable_joins_through_using_custom_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let first = w
        .author
        .related(Author::no_joins_comments_with_foreign_key)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L70", first.id.get());
    let (read, sql) = capture(
        w.author
            .related(Author::no_joins_comments_with_foreign_key)
            .first()
            .on(&tx),
    )
    .await;
    read.unwrap();
    queries("L71", &sql);
    let (other, sql) = capture(
        w.author
            .related(Author::comments_with_foreign_key)
            .first()
            .on(&tx),
    )
    .await;
    check("L70#0", &other.unwrap().unwrap().id);
    queries("L72", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_to_a_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let mut rows = w
        .author
        .related(Author::no_joins_comments)
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|c| *c.id.get());
    check("L76", &rows);
    let (read, sql) = capture(w.author.related(Author::no_joins_comments).all().on(&tx)).await;
    read.unwrap();
    queries_tail("L78", &sql);
    let (rows, sql) = capture(w.author.related(Author::comments).all().on(&tx)).await;
    let mut rows = rows.unwrap();
    rows.sort_by_key(|c| *c.id.get());
    check("L76#0", &rows);
    queries("L79", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_appending_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let size = || async {
        w.author
            .related(Author::no_joins_comments)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len()
    };
    let before = size().await;
    Comment::new()
        .set(Comment::post_id, w.post.id)
        .set(Comment::body, "text")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let after = size().await;
    check("L83", &(after - before));
    check("L83/1:assert_equal", &after);
    let (read, sql) = capture(w.author.related(Author::no_joins_comments).all().on(&tx)).await;
    read.unwrap();
    queries("L86", &sql);
    let (read, sql) = capture(w.author.related(Author::comments).all().on(&tx)).await;
    read.unwrap();
    queries("L87", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_appending_on_disable_joins_through_using_custom_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let size = || async {
        w.author
            .related(Author::no_joins_comments_with_foreign_key)
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len()
    };
    let before = size().await;
    Comment::new()
        .set(Comment::post_id, w.post.id)
        .set(Comment::body, "text")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let after = size().await;
    check("L91", &(after - before));
    check("L91/1:assert_equal", &after);
    let (read, sql) = capture(
        w.author
            .related(Author::no_joins_comments_with_foreign_key)
            .all()
            .on(&tx),
    )
    .await;
    read.unwrap();
    queries("L94", &sql);
    let (read, sql) = capture(
        w.author
            .related(Author::comments_with_foreign_key)
            .all()
            .on(&tx),
    )
    .await;
    read.unwrap();
    queries("L95", &sql);
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_empty_on_disable_joins_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let bob = Author::find(3).on(&tx).await.unwrap();
    // Rails counts the statements of building the relation, then the read when `assert_equal`
    // loads it; here the terminal call sends all of them, the last one is the read.
    let (rows, sql) = capture(bob.related(Author::comments).all().on(&tx)).await;
    check("L100#0", &(sql.statements.len() - 1));
    check("L100#0/1:assert_equal", &(sql.statements.len() - 1));
    csql("L100#1", &sql.nth(sql.statements.len() - 1));
    check("L100#1", &relation("Comment", &rows));
    let (rows, sql) = capture(bob.related(Author::no_joins_comments).all().on(&tx)).await;
    check("L101#0", &(sql.statements.len() - 1));
    check("L101#0/1:assert_equal", &(sql.statements.len() - 1));
    csql("L101#0", &sql.nth(0));
    csql("L101#1", &sql.nth(sql.statements.len() - 1));
    check("L101#1", &relation("Comment", &rows));
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_empty_on_disable_joins_through_using_custom_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    let bob = Author::find(3).on(&tx).await.unwrap();
    let (rows, sql) = capture(bob.related(Author::comments_with_foreign_key).all().on(&tx)).await;
    check("L106#0", &(sql.statements.len() - 1));
    check("L106#0/1:assert_equal", &(sql.statements.len() - 1));
    csql("L106#1", &sql.nth(sql.statements.len() - 1));
    check("L106#1", &relation("Comment", &rows));
    let (rows, sql) = capture(
        bob.related(Author::no_joins_comments_with_foreign_key)
            .all()
            .on(&tx),
    )
    .await;
    check("L107#0", &(sql.statements.len() - 1));
    check("L107#0/1:assert_equal", &(sql.statements.len() - 1));
    csql("L107#0", &sql.nth(0));
    csql("L107#1", &sql.nth(sql.statements.len() - 1));
    check("L107#1", &relation("Comment", &rows));
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_pluck_on_disable_joins_through_a_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let pluck = |rows: Vec<Id<Rating>>| {
        let mut ids: Vec<i64> = rows.iter().map(|i| *i.get()).collect();
        ids.sort_unstable();
        ids
    };
    let of_comment = Rating::query()
        .filter(Rating::comment_id.eq(w.rating1.comment_id.unwrap()))
        .pluck(Rating::id)
        .on(&tx)
        .await;
    let rating_ids = pluck(of_comment.unwrap());
    check("L112#1", &rating_ids);
    check("L113#1", &rating_ids);
    let (rows, sql) = capture(
        w.author
            .related(Author::ratings)
            .select(Rating::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L112#0", &sql.statements.len());
    check("L112#0/1:assert_equal", &sql.statements.len());
    check("L112#1", &pluck(rows.unwrap()));
    let (rows, sql) = capture(
        w.author
            .related(Author::no_joins_ratings)
            .select(Rating::id)
            .all()
            .on(&tx),
    )
    .await;
    check("L113#0", &sql.statements.len());
    check("L113#0/1:assert_equal", &sql.statements.len());
    csql("L113#0", &sql);
    check("L113#1", &pluck(rows.unwrap()));
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_count_on_disable_joins_through_a_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let of_comment = Rating::query()
        .filter(Rating::comment_id.eq(w.rating1.comment_id.unwrap()))
        .count()
        .on(&tx)
        .await;
    let ratings_count = of_comment.unwrap();
    check("L118#1", &ratings_count);
    check("L119#1", &ratings_count);
    let (n, sql) = capture(w.author.related(Author::ratings).count().on(&tx)).await;
    queries_count("L118#0", &sql);
    check("L118#1", &n.unwrap());
    let (n, sql) = capture(w.author.related(Author::no_joins_ratings).count().on(&tx)).await;
    queries("L119#0", &sql);
    check("L119#1", &n.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_count_on_disable_joins_using_relation_with_scope(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let (n, sql) = capture(w.author.related(Author::good_ratings).count().on(&tx)).await;
    queries_count("L123#0", &sql);
    check("L123#1", &n.unwrap());
    let (n, sql) = capture(
        w.author
            .related(Author::no_joins_good_ratings)
            .count()
            .on(&tx),
    )
    .await;
    queries("L124#0", &sql);
    check("L124#1", &n.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_to_a_on_disable_joins_with_multiple_scopes(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let (rows, sql) = capture(w.author.related(Author::good_ratings).all().on(&tx)).await;
    queries_count("L128#0", &sql);
    check("L128#1", &vec![&w.rating1, &w.rating2]);
    check("L128#1", &rows.unwrap());
    let (rows, sql) = capture(
        w.author
            .related(Author::no_joins_good_ratings)
            .all()
            .on(&tx),
    )
    .await;
    queries("L129#0", &sql);
    check("L129#1", &vec![&w.rating1, &w.rating2]);
    check("L129#1", &rows.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_preloading_has_many_through_disable_joins(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    setup(&tx).await;
    unchecked(
        "L133",
        &["assert_queries_count"],
        "a `through` preload is one joined statement, not one per link (D95)",
    );
    let (read, sql) = capture(
        Author::query()
            .preload(Author::no_joins_good_ratings)
            .all()
            .on(&tx),
    )
    .await;
    read.unwrap();
    check("L134", &sql.statements.len());
    check("L134/1:assert_equal", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_polymophic_disable_joins_through_counting(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let (n, sql) = capture(w.author.related(Author::ordered_members).count().on(&tx)).await;
    queries_count("L138#0", &sql);
    check("L138#1", &n.unwrap());
    let (n, sql) = capture(
        w.author
            .related(Author::no_joins_ordered_members)
            .count()
            .on(&tx),
    )
    .await;
    queries("L139#0", &sql);
    check("L139#1", &n.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_polymophic_disable_joins_through_ordering(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let (rows, sql) = capture(w.author.related(Author::ordered_members).all().on(&tx)).await;
    queries_count("L143#0", &sql);
    check("L143#1", &vec![&w.member2, &w.member]);
    check("L143#1", &rows.unwrap());
    let (rows, sql) = capture(
        w.author
            .related(Author::no_joins_ordered_members)
            .all()
            .on(&tx),
    )
    .await;
    queries("L144#0", &sql);
    check("L144#1", &vec![&w.member2, &w.member]);
    check("L144#1", &rows.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_polymorphic_disable_joins_through_reordering(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let (rows, sql) = capture(
        w.author
            .related(Author::ordered_members)
            .reorder(Member::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    queries_count("L148#0", &sql);
    check("L148#1", &vec![&w.member, &w.member2]);
    check("L148#1", &rows.unwrap());
    let q = w
        .author
        .related(Author::no_joins_ordered_members)
        .reorder(Member::id.asc());
    let (rows, sql) = capture(q.all().on(&tx)).await;
    queries("L149#0", &sql);
    check("L149#1", &vec![&w.member, &w.member2]);
    check("L149#1", &rows.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_polymorphic_disable_joins_through_ordered_scopes(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let q = w
        .author
        .related(Author::ordered_members)
        .filter(Member::name.is_null());
    let (rows, sql) = capture(q.all().on(&tx)).await;
    queries_count("L153#0", &sql);
    check("L153#1", &vec![&w.member2, &w.member]);
    check("L153#1", &rows.unwrap());
    let q = w
        .author
        .related(Author::no_joins_ordered_members)
        .filter(Member::name.is_null());
    let (rows, sql) = capture(q.all().on(&tx)).await;
    queries("L154#0", &sql);
    check("L154#1", &vec![&w.member2, &w.member]);
    check("L154#1", &rows.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_polymorphic_disable_joins_through_ordered_chained_scopes(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let member_type = *w.member.member_type_id.as_ref().unwrap();
    let member3 = Member::new()
        .set(Member::member_type_id, member_type)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let member4 = Member::new()
        .set(Member::member_type_id, member_type)
        .set(Member::name, "named")
        .create()
        .on(&tx)
        .await
        .unwrap();
    Comment::new()
        .set(Comment::post_id, w.post2.id)
        .set(Comment::body, "text")
        .set(Comment::origin, member3.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    Comment::new()
        .set(Comment::post_id, w.post2.id)
        .set(Comment::body, "text")
        .set(Comment::origin, member4.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let q = w
        .author
        .related(Author::ordered_members)
        .filter(Member::name.is_null())
        .filter(Member::member_type_id.eq(member_type));
    let (rows, sql) = capture(q.all().on(&tx)).await;
    queries_count("L163#0", &sql);
    check("L163#1", &vec![&member3, &w.member2, &w.member]);
    check("L163#1", &rows.unwrap());
    let q = w
        .author
        .related(Author::no_joins_ordered_members)
        .filter(Member::name.is_null())
        .filter(Member::member_type_id.eq(member_type));
    let (rows, sql) = capture(q.all().on(&tx)).await;
    check("L164#0", &sql.statements.len());
    check("L164#0/1:assert_equal", &sql.statements.len());
    if Dialect::current() == Dialect::Postgres {
        // The three members of one post tie on `ORDER BY comments.post_id DESC`; PostgreSQL's sort
        // is not stable, so the ids of the last statement's `IN` list come in the order the
        // database returned the tied rows (known gap `disable-joins-tie-order`). The first two
        // statements are compared.
        check_sql_head(
            "L164#0",
            &Sql {
                statements: sql.statements[..2].to_vec(),
                binds: sql.binds[..2].to_vec(),
            },
        );
    } else {
        csql("L164#0", &sql);
    }
    check("L164#1", &vec![&member3, &w.member2, &w.member]);
    check("L164#1", &rows.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_polymorphic_disable_joins_through_ordered_scope_limits(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let q = w
        .author
        .related(Author::ordered_members)
        .filter(Member::name.is_null())
        .limit(1);
    let (rows, sql) = capture(q.all().on(&tx)).await;
    queries_count("L168#0", &sql);
    check("L168#1", &vec![&w.member2]);
    check("L168#1", &rows.unwrap());
    let q = w
        .author
        .related(Author::no_joins_ordered_members)
        .filter(Member::name.is_null())
        .limit(1);
    let (rows, sql) = capture(q.all().on(&tx)).await;
    queries("L169#0", &sql);
    check("L169#1", &vec![&w.member2]);
    check("L169#1", &rows.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_polymorphic_disable_joins_through_ordered_scope_first(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let q = w
        .author
        .related(Author::ordered_members)
        .filter(Member::name.is_null());
    let (row, sql) = capture(q.first().on(&tx)).await;
    queries_count("L173#0", &sql);
    check("L173#1", &w.member2);
    check("L173#1", &row.unwrap());
    let q = w
        .author
        .related(Author::no_joins_ordered_members)
        .filter(Member::name.is_null());
    let (row, sql) = capture(q.first().on(&tx)).await;
    queries("L174#0", &sql);
    check("L174#1", &w.member2);
    check("L174#1", &row.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_order_applied_in_double_join(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let (rows, sql) = capture(w.author.related(Author::members).all().on(&tx)).await;
    queries_count("L178#0", &sql);
    check("L178#1", &vec![&w.member2, &w.member]);
    check("L178#1", &rows.unwrap());
    let (rows, sql) = capture(w.author.related(Author::no_joins_members).all().on(&tx)).await;
    queries("L179#0", &sql);
    check("L179#1", &vec![&w.member2, &w.member]);
    check("L179#1", &rows.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_first_and_scope_applied_in_double_join(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let q = w
        .author
        .related(Author::members)
        .filter(Member::name.is_null());
    let (row, sql) = capture(q.first().on(&tx)).await;
    queries_count("L183#0", &sql);
    check("L183#1", &w.member2);
    check("L183#1", &row.unwrap());
    let q = w
        .author
        .related(Author::no_joins_members)
        .filter(Member::name.is_null());
    let (row, sql) = capture(q.first().on(&tx)).await;
    queries("L184#0", &sql);
    check("L184#1", &w.member2);
    check("L184#1", &row.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_first_and_scope_in_double_join_applies_order_in_memory(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let q = w
        .author
        .related(Author::no_joins_members)
        .filter(Member::name.is_null());
    let (read, sql) = capture(q.first().on(&tx)).await;
    read.unwrap();
    check_match("L189", sql.statements.last().unwrap(), "ORDER BY");
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_limit_and_scope_applied_in_double_join(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let q = w
        .author
        .related(Author::members)
        .filter(Member::name.is_null())
        .limit(1);
    let (rows, sql) = capture(q.all().on(&tx)).await;
    queries_count("L193#0", &sql);
    check("L193#1", &vec![&w.member2]);
    check("L193#1", &rows.unwrap());
    let q = w
        .author
        .related(Author::no_joins_members)
        .filter(Member::name.is_null())
        .limit(1);
    let (rows, sql) = capture(q.all().on(&tx)).await;
    queries("L194#0", &sql);
    check("L194#1", &vec![&w.member2]);
    check("L194#1", &rows.unwrap());
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_limit_and_scope_in_double_join_applies_limit_in_memory(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let w = setup(&tx).await;
    let q = w
        .author
        .related(Author::no_joins_members)
        .filter(Member::name.is_null());
    let (read, sql) = capture(q.first().on(&tx)).await;
    read.unwrap();
    check_match("L199", sql.statements.last().unwrap(), "LIMIT 1");
}

#[tokio::test]
async fn associations__has_many_through_disable_joins_associations__test_ordered_disable_joins_through_with_composite_primary_key_source(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = CpkAuthor::new()
        .set(CpkAuthor::name, "Eddie")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let order1 = CpkOrder::new()
        .set(CpkOrder::shop_id, 1)
        .set(CpkOrder::id, 1)
        .set(CpkOrder::status, "open")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let order2 = CpkOrder::new()
        .set(CpkOrder::shop_id, 1)
        .set(CpkOrder::id, 2)
        .set(CpkOrder::status, "closed")
        .create()
        .on(&tx)
        .await
        .unwrap();
    CpkBook::new()
        .set(CpkBook::author_id, author.id)
        .set(CpkBook::id, 1)
        .set(CpkBook::title, "first")
        .set(CpkBook::order_id, Some(order1.id))
        .set(CpkBook::shop_id, Some(order1.shop_id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    CpkBook::new()
        .set(CpkBook::author_id, author.id)
        .set(CpkBook::id, 2)
        .set(CpkBook::title, "second")
        .set(CpkBook::order_id, Some(order2.id))
        .set(CpkBook::shop_id, Some(order2.shop_id))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let joined = author.related(CpkAuthor::orders).all().on(&tx).await;
    check("L209#0", &joined.unwrap());
    let rows = author
        .related(CpkAuthor::no_joins_orders)
        .all()
        .on(&tx)
        .await;
    check("L209#0", &rows.as_ref().unwrap());
    check("L210#0", &rows.unwrap());
}
