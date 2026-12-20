//! The structural-compatibility rows of `relation/or_test.rb` (D118): `Query::or` rejects
//! two queries that differ in more than their conditions.

use loco_orm_conformance::ar::assoc::Post;
use loco_orm_conformance::prelude::*;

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

#[tokio::test]
async fn relation__or__test_structurally_incompatible_values() {
    // The first six raise (the rows above); the seventh, `Post.from("posts").or(Post.from("posts"))`
    // (L168, `assert_nothing_raised`), merges two queries with the same `from`, which is allowed.
    // The recorded value is the relation's SQL text, which has no typed form: the check is that
    // the `or` builds and runs.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let from_posts = || Post::query().from_query(Post::query());
    let result = from_posts().or(from_posts()).all().on(&tx).await;
    check("L168/0:assert", &result.is_ok());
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
    let mut rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::filter(Post::id.eq(id_of(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    check("L16", &rows);
}

#[tokio::test]
async fn relation__or__test_or_identity() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::filter(Post::id.eq(id_of(1))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    check("L21", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_null_left() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut rows = Post::query()
        .none()
        .or(Post::filter(Post::id.eq(id_of(1))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    check("L26", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_null_right() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::query().none())
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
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
    let mut rows = Post::query()
        .none()
        .or(Post::query().none())
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    check("L45", &rows);
}

#[tokio::test]
async fn relation__or__test_or_without_left_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut rows = Post::query()
        .or(Post::filter(Post::id.eq(id_of(1))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    check("L50", &rows);
}

#[tokio::test]
async fn relation__or__test_or_without_right_where() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::query())
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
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
    let mut rows = Post::filter(Post::id.eq(id_of(1)))
        .or(containing_the_letter_a())
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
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
    let loaded = Post::filter(Post::id.eq(id_of(1)))
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L132", &loaded.loaded());
    let mut rows = Post::filter(Post::id.eq(id_of(1)))
        .or(Post::filter(Post::id.eq(id_of(2))))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    check("L133", &rows);
}

#[tokio::test]
async fn relation__or__test_or_with_references_inequality() {
    let cx = Cx::new(&["posts", "authors", "author_addresses"]).await;
    let tx = cx.tx().await;
    // `includes(:author).where(authors: {id: 1}).or(includes(:author).where(title: ..))`: the
    // filter on the joined table needs the join, so both sides join and compare `authors.id`.
    let mut rows = Post::query()
        .left_joins(Post::author)
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .or(Post::query()
            .left_joins(Post::author)
            .filter(Post::title.eq("I don't have any comments")))
        .all()
        .on(&tx)
        .await
        .unwrap();
    rows.sort_by_key(|p| p.id.into_inner());
    check("L149", &rows);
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
    let mut level: Vec<Query<Paragraph>> = (0..1001_i64)
        .map(|i| {
            Paragraph::filter(
                Paragraph::id.eq(Id::<Paragraph>::new(i)) & Paragraph::book_id.eq(i * i),
            )
        })
        .collect();
    // `paragraphs.inject(&:or)`, folded as a balanced tree so that the nesting stays shallow.
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len() / 2 + 1);
        let mut it = level.into_iter();
        while let Some(a) = it.next() {
            next.push(match it.next() {
                Some(b) => a.or(b),
                None => a,
            });
        }
        level = next;
    }
    let n = level.pop().unwrap().count().on(&tx).await.unwrap();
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
