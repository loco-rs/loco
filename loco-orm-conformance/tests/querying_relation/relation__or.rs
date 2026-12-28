//! The structural-compatibility rows of `relation/or_test.rb` (D118): `Query::or` rejects
//! two queries that differ in more than their conditions.

use loco_orm::raw;
use loco_orm::sql::raw_expr;
use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

use std::borrow::Borrow;

/// `fixtures :posts` (`or_test.rb:10`).
const FIXTURES: &[&str] = &["posts"];

/// The message of the `ArgumentError` Rails raised.
fn message<T>(result: &loco_orm::Result<T>) -> String {
    match result {
        Err(loco_orm::Error::Configuration(message)) => message.clone(),
        _ => String::new(),
    }
}

#[tokio::test]
async fn relation__or__test_or_with_incompatible_single_value_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = Post::query()
        .distinct()
        .filter(Post::id.eq(Id::new(1)))
        .or(Post::filter(Post::id.in_list([Id::new(2), Id::new(3)])))
        .all()
        .on(&tx)
        .await;
    check_err("L66", &result);
    check("L70", &message(&result));
}

#[tokio::test]
async fn relation__or__test_or_with_incompatible_multi_value_relations() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = Post::query()
        .order(Post::body.asc())
        .filter(Post::id.eq(Id::new(1)))
        .or(Post::filter(Post::id.in_list([Id::new(2), Id::new(3)])).order(Post::id.desc()))
        .all()
        .on(&tx)
        .await;
    check_err("L74", &result);
    check("L78", &message(&result));
}

#[tokio::test]
async fn relation__or__test_or_with_incompatible_unscope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let result = Post::query()
        .order(Post::body.asc())
        .filter(Post::id.eq(Id::new(1)))
        .unscope(loco_orm::Clause::Order)
        .or(Post::query()
            .order(Post::body.asc())
            .filter(Post::id.eq(Id::new(2))))
        .all()
        .on(&tx)
        .await;
    check_err("L100", &result);
    check("L104", &message(&result));
}

/// `assert_nothing_raised` around seven `or`s: a clause given twice on the left and once on the right
/// is no difference. An `or` that is refused fails when the query runs, so each one runs.
#[tokio::test]
async fn relation__or__test_structurally_incompatible_values() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    let post = Post::query;
    let author = Post::author;
    let includes = post()
        .includes(author)
        .includes(author)
        .or(post().includes(author));
    check("L168/0:assert", &includes.all().on(&tx).await.is_ok());
    let eager_load = post()
        .eager_load(author)
        .eager_load(author)
        .or(post().eager_load(author));
    check("L168/0:assert", &eager_load.all().on(&tx).await.is_ok());
    let preload = post()
        .preload(author)
        .preload(author)
        .or(post().preload(author));
    check("L168/0:assert", &preload.all().on(&tx).await.is_ok());
    // `group(:author_id).group(:author_id).or(group(:author_id))`: each `group_records` adds its key.
    let group = post()
        .group_records(Post::author_id)
        .group_records(Post::author_id)
        .or(post().group_records(Post::author_id))
        .select(Post::author_id);
    check("L168/0:assert", &group.all().on(&tx).await.is_ok());
    let joins = post().joins(author).joins(author).or(post().joins(author));
    check("L168/0:assert", &joins.all().on(&tx).await.is_ok());
    let left_joins = post()
        .left_joins(author)
        .left_joins(author)
        .or(post().left_joins(author));
    check("L168/0:assert", &left_joins.all().on(&tx).await.is_ok());
    // `Post.from("posts").or(Post.from("posts"))`.
    let from = || post().from_text("posts");
    let rows = from().or(from()).all().on(&tx).await;
    check("L168/0:assert", &rows.is_ok());
}

// ---- the value rows (unit R3, D173) ------------------------------------------------------------
use loco_orm_conformance::ar::assoc::Author;
use loco_orm_conformance::models::Paragraph;

/// A relation as the oracle records it: its class and the rows it loads.
struct Rel<'a, M>(&'a str, &'a [M]);

impl<M: loco_orm_conformance::ser::Ser> loco_orm_conformance::ser::Ser for Rel<'_, M> {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__relation": self.0,
            "records": self.1.iter().map(loco_orm_conformance::ser::Ser::ser).collect::<Vec<_>>(),
        })
    }
}

const fn id_of(n: i64) -> Id<Post> {
    Id::new(n)
}

/// `Post.where(sql)`, the text both databases read.
fn where_text(sql: &str) -> Query<Post> {
    Post::filter(raw::condition(sql))
}

/// `where(sql).sort_by(&:id)`.
async fn sorted(query: Query<Post>, tx: &impl Executor) -> Vec<Post> {
    let mut rows = query.all().on(tx).await.unwrap();
    rows.sort_by_key(|post| post.id);
    rows
}

/// `scope :containing_the_letter_a, -> { where("body LIKE '%a%'") }`.
fn containing_the_letter_a(posts: Query<Post>) -> Query<Post> {
    posts.filter(raw::condition("body LIKE '%a%'"))
}

/// `scope :titled_with_an_apostrophe, -> { where("title LIKE '%''%'") }`.
fn titled_with_an_apostrophe(posts: Query<Post>) -> Query<Post> {
    posts.filter(raw::condition("title LIKE '%''%'"))
}

/// `scope :typographically_interesting, -> { containing_the_letter_a.or(titled_with_an_apostrophe) }`.
fn typographically_interesting(posts: Query<Post>) -> Query<Post> {
    containing_the_letter_a(posts.clone()).or(titled_with_an_apostrophe(posts))
}

#[tokio::test]
async fn relation__or__test_or_with_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The other side of the assertion is a query of its own: both are the recorded rows.
    let expected = where_text("id = 1 or id = 2").all().on(&tx).await;
    let rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::filter(Post::id.eq(id_of(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L16#0", &expected);
    check("L16#0", &rows);
}

#[tokio::test]
async fn relation__or__test_or_identity() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::filter(Post::id.eq(id_of(1))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L21", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_null_left() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Post::query()
        .none()
        .or(Post::filter(Post::id.eq(id_of(1))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L26", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_null_right() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::query().none())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L31", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_bind_params() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::filter(Post::id.eq(id_of(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    check("L40", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_null_both() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Post::query()
        .none()
        .or(Post::query().none())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L45", &rows);
}

#[tokio::test]
async fn relation__or__test_or_without_left_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Post::query()
        .or(Post::filter(Post::id.eq(id_of(1))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L50", &rows);
}

#[tokio::test]
async fn relation__or__test_or_without_right_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::query())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L55", &rows);
}

#[tokio::test]
async fn relation__or__test_or_preserves_other_querying_methods() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The other side of the assertion is a query of its own: both are the recorded rows.
    let expected = where_text("id = 1 or id = 2 or id = 3")
        .order(Post::body.asc())
        .all()
        .on(&tx)
        .await;
    let partial = || Post::query().order(Post::body.asc());
    let rows = partial()
        .filter(Post::id.eq(id_of(1)))
        .or(partial().filter(Post::id.in_list([id_of(2), id_of(3)])))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L61#0", &expected);
    check("L61#0", &rows);
    let rows = Post::query()
        .order(Post::body.asc())
        .filter(Post::id.eq(id_of(1)))
        .or(Post::query()
            .order(Post::body.asc())
            .filter(Post::id.in_list([id_of(2), id_of(3)])))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L62#0", &expected);
    check("L62#0", &rows);
}

#[tokio::test]
async fn relation__or__test_or_when_grouping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groups = || Post::filter(Post::id.lt(id_of(10))).group(Post::body);
    // The other side of the assertion is a query of its own: both are the recorded rows.
    let expected = groups()
        .having(raw::condition("COUNT(*) > 1 OR body like 'Such%'"))
        .select((Post::body, count()))
        .all()
        .on(&tx)
        .await
        .map(loco_orm_conformance::grouped::map);
    let counts = groups()
        .having(count().gt(1))
        .or(groups().having(Post::body.starts_with("Such")))
        .select((Post::body, count()))
        .all()
        .on(&tx)
        .await
        .map(loco_orm_conformance::grouped::map);
    check("L110#0", &expected);
    check("L110#0", &counts);
}

#[tokio::test]
async fn relation__or__test_or_with_named_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The other side of the assertion is a query of its own: both are the recorded rows.
    let expected = where_text("id = 1 or body LIKE '%a%'").all().on(&tx).await;
    let rows = Post::filter(Post::id.eq(id_of(1)))
        .or(containing_the_letter_a(Post::query()))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L115#0", &Rel("Post", &expected.unwrap()));
    check("L115#0", &Rel("Post", &rows));
}

#[tokio::test]
async fn relation__or__test_or_inside_named_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Post.order(id: :desc).typographically_interesting`: the scope's own `or` runs on the ordered relation.
    let expected = where_text("body LIKE '%a%' OR title LIKE '%''%'")
        .order(raw_expr::<i64>("id DESC"))
        .all()
        .on(&tx)
        .await;
    check("L120#0", &Rel("Post", &expected.unwrap()));
    let rows = Post::query()
        .order(Post::id.desc())
        .scope(typographically_interesting)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L120#0", &Rel("Post", &rows));
}

#[tokio::test]
async fn relation__or__test_or_on_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `p.load` then `p.or(..)`: the rows are in a `Loaded` handle and `or` is asked of the query they came from, so
    // that `or` leaves the loaded rows of its receiver behind is not asked: the handle has no `or`.
    let p = Post::filter(Post::id.eq(id_of(1)));
    let loaded = p.clone().load().on(&tx).await.unwrap();
    check("L132", &loaded.loaded());
    let rows = p
        .or(Post::filter(Post::id.eq(id_of(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L133", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_references_inequality() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    // `includes(:author).where(authors: {id: 1}).or(includes(:author).where(title: ..))`: only the left side refers to
    // the included table (D6100: its condition is text, with the reference named).
    let joined = || Post::query().includes(Post::author);
    let mut rows = joined()
        .references(Post::author)
        .filter(raw::condition("authors.id = ?").bind(1_i64))
        .or(joined().filter(Post::title.eq("I don't have any comments")))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    let posts: Vec<Post> = rows
        .iter()
        .map(|p| Borrow::<Post>::borrow(p).clone())
        .collect();
    // `Author.find(1).posts + Post.where(title: ..)`, the other side.
    let author = Author::find(Id::new(1)).on(&tx).await.unwrap();
    let mut expected = author.related(Author::posts).all().on(&tx).await.unwrap();
    let titled = Post::filter(Post::title.eq("I don't have any comments"));
    expected.extend(titled.all().on(&tx).await.unwrap());
    expected.sort_by_key(|p| p.id);
    check("L149#0", &expected);
    check("L149#0", &posts);
}

#[tokio::test]
async fn relation__or__test_or_with_scope_on_association() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    use loco_orm_conformance::ar::assoc::r3::RAuthor;
    // `Author.first`, then `author.top_posts.or(author.other_top_posts)`: the SQL of the relation.
    let author = RAuthor::query().first().on(&tx).await.unwrap().unwrap();
    let both = author
        .related(RAuthor::top_posts)
        .or(author.related(RAuthor::other_top_posts));
    check_relation_sql("L154", &Sql::of(&both, cx.db().dialect()));
}

#[tokio::test]
async fn relation__or__test_too_many_or() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["paragraphs"]).await;
    let tx = cx.tx().await;
    let paragraphs = (0..1001_i64).map(|i| {
        Paragraph::filter(Paragraph::id.eq(Id::<Paragraph>::new(i)) & Paragraph::book_id.eq(i * i))
    });
    // `paragraphs.inject(&:or).count`
    let any = paragraphs.reduce(Query::or).unwrap();
    let n = any.count().on(&tx).await.unwrap();
    check("L191", &n);
}

// ---- STI row (unit T3, D126) -------------------------------------------------------------------
mod sti {
    use loco_orm_conformance::ar::assoc::t3::{Post, SpecialPost};
    use loco_orm_conformance::prelude::*;

    /// `Post.where(id: 1).or(SpecialPost.all)`: a subtype's relation read as the base.
    #[tokio::test]
    async fn relation__or__test_or_with_sti_relation() {
        let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
        let tx = cx.tx().await;
        // `Post.where("id = 1 or id = 2").sort_by(&:id)`, the other side.
        let mut expected = Post::filter(loco_orm::raw::condition("id = 1 or id = 2"))
            .all()
            .on(&tx)
            .await
            .unwrap();
        expected.sort_by_key(|p| p.id.into_inner());
        check("L125#0", &expected);
        let mut rows = Post::query()
            .filter(Post::id.eq(Id::<Post>::new(1)))
            .or(SpecialPost::query().widen::<Post>())
            .all()
            .on(&tx)
            .await
            .unwrap();
        rows.sort_by_key(|p| p.id.into_inner());
        check("L125#0", &rows);
    }
}

// ---- `or` over `unscope` (unit DS, D217) ------------------------------------------------------

#[tokio::test]
async fn relation__or__test_or_with_unscope_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The other side of the assertion is a query of its own: both are the recorded rows.
    let expected = sorted(where_text("id = 1 or id = 2"), &tx).await;
    let partial = || Post::filter(Post::id.eq(Id::new(1)) & Post::id.ne(Id::new(2)));
    let mut rows = partial()
        .or(partial()
            .unscope(loco_orm::Clause::Where)
            .filter(Post::id.eq(Id::new(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id);
    check("L84#0", &expected);
    check("L84#0", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_unscope_where_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let partial = || Post::filter(Post::id.eq(Id::new(1))).filter(Post::id.ne(Id::new(2)));
    let mut rows = partial()
        .or(partial().unscope(Post::id).filter(Post::id.eq(Id::new(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id);
    check("L90", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_unscope_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // The other side of the assertion is a query of its own: both are the recorded rows.
    let expected = sorted(where_text("id = 1 or id = 2"), &tx).await;
    let mut rows = Post::query()
        .order(Post::body.asc())
        .filter(Post::id.eq(Id::new(1)))
        .unscope(loco_orm::Clause::Order)
        .or(Post::filter(Post::id.eq(Id::new(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id);
    check("L95#0", &expected);
    check("L95#0", &rows);
    let mut rows = Post::query()
        .order(Post::id.asc())
        .filter(Post::id.eq(Id::new(1)))
        .or(Post::query()
            .order(Post::id.asc())
            .filter(Post::id.eq(Id::new(2)))
            .unscope(loco_orm::Clause::Order))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id);
    check("L96#0", &expected);
    check("L96#0", &rows);
}
