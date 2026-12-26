//! The structural-compatibility rows of `relation/or_test.rb` (D118): `Query::or` rejects
//! two queries that differ in more than their conditions.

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
    // `group(:author_id).group(:author_id)`: one `group` takes the list. A grouped query selects.
    let group = post()
        .group((Post::author_id, Post::author_id))
        .or(post().group((Post::author_id, Post::author_id)))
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

/// `scope :containing_the_letter_a, -> { where("body LIKE '%a%'") }`.
fn containing_the_letter_a() -> Query<Post> {
    Post::filter(Post::body.contains("a"))
}

/// `scope :titled_with_an_apostrophe, -> { where("title LIKE '%''%'") }`.
fn titled_with_an_apostrophe() -> Query<Post> {
    Post::filter(Post::title.contains("'"))
}

/// `scope :typographically_interesting, -> { containing_the_letter_a.or(titled_with_an_apostrophe) }`.
fn typographically_interesting() -> Query<Post> {
    containing_the_letter_a().or(titled_with_an_apostrophe())
}

#[tokio::test]
async fn relation__or__test_or_with_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::filter(Post::id.eq(id_of(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L16", &rows);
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
    let partial = || Post::query().order(Post::body.asc());
    let rows = partial()
        .filter(Post::id.eq(id_of(1)))
        .or(partial().filter(Post::id.in_list([id_of(2), id_of(3)])))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L61", &rows);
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
    check("L62", &rows);
}

#[tokio::test]
async fn relation__or__test_or_when_grouping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let groups = || Post::filter(Post::id.lt(id_of(10))).group(Post::body);
    let counts = groups()
        .having(count().gt(1))
        .or(groups().having(Post::body.starts_with("Such")))
        .select((Post::body, count()))
        .all()
        .on(&tx)
        .await
        .map(loco_orm_conformance::grouped::map);
    check("L110", &counts);
}

#[tokio::test]
async fn relation__or__test_or_with_named_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = Post::filter(Post::id.eq(id_of(1)))
        .or(containing_the_letter_a())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L115", &Rel("Post", &rows));
}

#[tokio::test]
async fn relation__or__test_or_inside_named_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let rows = typographically_interesting()
        .order(Post::id.desc())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L120", &Rel("Post", &rows));
}

#[tokio::test]
async fn relation__or__test_or_on_loaded_relation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `p.load` then `p.or(..)`: a loaded relation is a value here; `or` builds a new query.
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
    // `includes(:author).where(authors: {id: 1}).or(includes(:author).where(title: ..))`: a condition
    // on the included table makes `includes` an `eager_load`.
    let mut rows = Post::query()
        .eager_load(Post::author)
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .or(Post::query()
            .eager_load(Post::author)
            .filter(Post::title.eq("I don't have any comments")))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    let posts: Vec<Post> = rows
        .iter()
        .map(|p| Borrow::<Post>::borrow(p).clone())
        .collect();
    check("L149", &posts);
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
    if rails_skipped() || known_gap(OracleDialect::Postgres, "or-chain-stack-overflow") {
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
        let mut rows = Post::query()
            .filter(Post::id.eq(Id::<Post>::new(1)))
            .or(SpecialPost::query().widen::<Post>())
            .all()
            .on(&tx)
            .await
            .unwrap();
        rows.sort_by_key(|p| p.id.into_inner());
        check("L125", &rows);
    }
}

// ---- `or` over `unscope` (unit DS, D217) ------------------------------------------------------

#[tokio::test]
async fn relation__or__test_or_with_unscope_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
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
    check("L84", &rows);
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
    check("L95", &rows);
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
    check("L96", &rows);
}
