//! Unit QL (D230): the annotate rows of `relation_test.rb`, `relation/or_test.rb` and
//! `scoping/named_scoping_test.rb`, the statement-cache rows of `statement_cache_test.rb` and
//! the `bind_parameter_test.rb` rows that look into the adapter's prepared-statement registry.
//!
//! `StatementCache.create(conn) { |params| .. }` is `loco_orm::statement_cache::StatementCache`:
//! the query is built once with typed slots, rendered once per dialect, and every `execute` sends
//! the same text with its own values.

use loco_orm::statement_cache::StatementCache;
use loco_orm_conformance::ar::ql::{QlElectron, QlLiquid, QlMolecule};
use loco_orm_conformance::models::{Book, NumericData, Post, Topic};
use loco_orm_conformance::oracle::{check_match, known_gap, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

/// A row loco-orm cannot express yet: the report records the gap on whichever dialect runs.
fn gap(slug: &str) -> bool {
    known_gap(OracleDialect::Sqlite, slug) || known_gap(OracleDialect::Postgres, slug)
}

/// How many of the statements match `pattern` (the helper's own `assert_operator`).
fn matching(sql: &Sql, pattern: &str) -> usize {
    let re = regex::RegexBuilder::new(pattern)
        .multi_line(true)
        .build()
        .unwrap_or_else(|e| panic!("bad pattern {pattern}: {e}"));
    sql.statements.iter().filter(|s| re.is_match(s)).count()
}

/// The outer `assert_queries_match(pattern)` of a block, and the helper's count at `inner`.
#[track_caller]
fn queries_match(key: &str, inner: usize, sql: &Sql, pattern: &str) {
    check_match(key, &sql.statements.join("\n"), pattern);
    check(&format!("{key}/{inner}:assert_operator"), &matching(sql, pattern));
}

const FIXTURES_POSTS: &[&str] = &["posts", "authors", "author_addresses"];

fn post_one() -> Query<Post> {
    Post::filter(Post::id.eq(Id::<Post>::new(1)))
}

#[tokio::test]
async fn relation__test_relation_with_annotation_includes_comment_in_to_sql() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let sql = post_one()
        .annotate("foo")
        .to_sql_inline(cx.db().dialect())
        .unwrap_or_else(|e| panic!("to_sql: {e}"));
    check_match("L347", &sql, r"= 1 /\* foo \*/");
}

#[tokio::test]
async fn relation__test_relation_with_annotation_includes_comment_in_sql() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(post_one().annotate("foo").first(&tx)).await;
    queries_match("L352", 2, &sql, r"/\* foo \*/");
    check("L352/0:assert", &found.unwrap_or_else(|e| panic!("first: {e}")));
}

#[tokio::test]
async fn relation__test_relation_with_annotation_chains_sql_comments() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(post_one().annotate("foo").annotate("bar").first(&tx)).await;
    queries_match("L359", 2, &sql, r"/\* foo \*/ /\* bar \*/");
    check("L359/0:assert", &found.unwrap_or_else(|e| panic!("first: {e}")));
}

#[tokio::test]
async fn relation__test_relation_with_annotation_filters_sql_comment_delimiters() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let sql = post_one()
        .annotate("**//foo//**")
        .to_sql_inline(cx.db().dialect())
        .unwrap_or_else(|e| panic!("to_sql: {e}"));
    check_match("L366", &sql, r"= 1 /\* \*\* //foo// \*\* \*/");
}

#[tokio::test]
async fn relation__test_relation_with_annotation_includes_comment_in_count_query() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let (count, sql) = capture(Post::query().annotate("foo").count(&tx)).await;
    queries_match("L372", 3, &sql, r"/\* foo \*/");
    check("L372/0:assert_equal", &count.unwrap_or_else(|e| panic!("count: {e}")));
}

#[tokio::test]
async fn relation__test_relation_with_annotation_includes_comment_in_update_all_query() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let (updated, sql) = capture(
        Post::query()
            .annotate("foo")
            .change()
            .title("Same title")
            .update_all(&tx),
    )
    .await;
    queries_match("L380", 3, &sql, r"/\* foo \*/");
    check("L380/0:assert_equal", &updated.unwrap_or_else(|e| panic!("update_all: {e}")));
}

#[tokio::test]
async fn relation__test_relation_with_annotation_includes_comment_in_delete_all_query() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let (deleted, sql) = capture(Post::query().annotate("foo").delete_all(&tx)).await;
    queries_match("L388", 3, &sql, r"/\* foo \*/");
    check("L388/0:assert_equal", &deleted.unwrap_or_else(|e| panic!("delete_all: {e}")));
}

#[tokio::test]
async fn relation__test_relation_without_annotation_does_not_include_an_empty_comment() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(post_one().first(&tx)).await;
    check("L398", &sql.statements.is_empty());
    check("L399", &!sql.statements.iter().any(|s| s.contains("/*")));
}

#[tokio::test]
async fn relation__or__test_or_with_annotate() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let dialect = cx.db().dialect();
    let sql = |q: Query<Post>| {
        q.to_sql_inline(dialect)
            .unwrap_or_else(|e| panic!("to_sql: {e}"))
    };
    check_match(
        "L161",
        &sql(Post::query().annotate("foo").or(Post::query())),
        r#""posts" /\* foo \*/\z"#,
    );
    check_match(
        "L162",
        &sql(Post::query().annotate("foo").or(Post::query().annotate("foo"))),
        r#""posts" /\* foo \*/\z"#,
    );
    check_match(
        "L163",
        &sql(Post::query().annotate("foo").or(Post::query().annotate("bar"))),
        r#""posts" /\* foo \*/\z"#,
    );
    check_match(
        "L164",
        &sql(Post::query()
            .annotate("foo")
            .annotate("bar")
            .or(Post::query().annotate("foo"))),
        r#""posts" /\* foo \*/ /\* bar \*/\z"#,
    );
}

/// `scope :including_annotate_in_scope, Proc.new { annotate("from-scope") }`.
fn including_annotate_in_scope() -> Query<Topic> {
    Topic::query().annotate("from-scope")
}

#[tokio::test]
async fn scoping__named_scoping__test_scope_with_annotation() {
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (scoped, sql) = capture(including_annotate_in_scope().order_by(Topic::id).all(&tx)).await;
    queries_match("L624", 1, &sql, r"/\* from-scope \*/");
    let scoped = scoped.unwrap_or_else(|e| panic!("scope: {e}"));
    check("L624/0:assert_equal", &scoped);
}

// ---- statement_cache_test.rb ----------------------------------------------------------

async fn book(db: &impl Executor, name: &str, author_id: Option<i64>) -> Book {
    let mut book = Book::new().name(name);
    if let Some(author_id) = author_id {
        book = book.author_id(author_id);
    }
    book.create(db)
        .await
        .unwrap_or_else(|e| panic!("create book: {e}"))
}

#[tokio::test]
async fn statement_cache__test_statement_cache() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    book(db, "my book", None).await;
    book(db, "my other book", None).await;
    let cache = StatementCache::<Book, (String,)>::new(|(name,)| Book::filter(Book::name.eq(name)));
    let found = cache.execute(("my book".to_owned(),), db).await.unwrap_or_else(|e| panic!("{e}"));
    check("L26", &found[0].name);
    let found = cache
        .execute(("my other book".to_owned(),), db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L28", &found[0].name);
}

#[tokio::test]
async fn statement_cache__test_statement_cache_id() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let first = book(db, "my book", None).await;
    let second = book(db, "my other book", None).await;
    let cache = StatementCache::<Book, (Id<Book, i32>,)>::new(|(id,)| Book::filter(Book::id.eq(id)));
    let found = cache.execute((first.id,), db).await.unwrap_or_else(|e| panic!("{e}"));
    check("L40", &found[0].name);
    let found = cache.execute((second.id,), db).await.unwrap_or_else(|e| panic!("{e}"));
    check("L42", &found[0].name);
}

#[tokio::test]
async fn statement_cache__test_find_or_create_by() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    book(db, "my book", None).await;
    let a = Book::query()
        .find_or_create_by(Book::name.eq("my book"), Book::new(), db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let b = Book::query()
        .find_or_create_by(Book::name.eq("my other book"), Book::new(), db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L51", &a.name);
    check("L52", &b.name);
}

#[tokio::test]
async fn statement_cache__test_statement_cache_with_simple_statement() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let cache = StatementCache::<Book, ()>::new(|()| {
        Book::filter(Book::name.eq("my book")).filter(Book::author_id.gt(3_i64))
    });
    book(db, "my book", Some(4)).await;
    let books = cache.execute((), db).await.unwrap_or_else(|e| panic!("{e}"));
    check("L63", &books[0].name);
}

#[tokio::test]
async fn statement_cache__test_statement_cache_with_complex_statement() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let cache = StatementCache::<QlLiquid, ()>::new(|()| {
        QlLiquid::query()
            .join(QlLiquid::molecules)
            .join(QlMolecule::electrons)
            .filter(QlMolecule::name.eq("dioxane") & QlElectron::name.eq("lepton"))
    });
    let salty = QlLiquid::new()
        .name("salty")
        .create(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let molecule = QlMolecule::new()
        .liquid_id(*salty.id.get() as i32)
        .name("dioxane")
        .create(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    QlElectron::new()
        .molecule_id(*molecule.id.get() as i32)
        .name("lepton")
        .create(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let liquids = cache.execute((), db).await.unwrap_or_else(|e| panic!("{e}"));
    check("L76", &liquids[0].name);
}

#[tokio::test]
async fn statement_cache__test_statement_cache_with_strictly_cast_attribute() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    NumericData::new()
        .temperature(1.5)
        .create(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let found = NumericData::find_by(NumericData::temperature.eq(1.5), db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L81", &found);
}

#[tokio::test]
async fn statement_cache__test_statement_cache_values_differ() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let cache = StatementCache::<Book, ()>::new(|()| Book::filter(Book::name.eq("my book")));
    for _ in 0..3 {
        book(db, "my book", None).await;
    }
    cache.execute((), db).await.unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..3 {
        book(db, "my book", None).await;
    }
    let additional_books = cache.execute((), db).await.unwrap_or_else(|e| panic!("{e}"));
    // `assert_not_equal first_books, additional_books` records the second list.
    check("L100", &additional_books);
}

#[tokio::test]
async fn statement_cache__test_unprepared_statements_dont_share_a_cache_with_prepared_statements() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    book(db, "my book", None).await;
    book(db, "my other book", None).await;
    // The first read goes through a cached statement; the second is a statement of its own.
    let by_name = StatementCache::<Book, (String,)>::new(|(name,)| Book::filter(Book::name.eq(name)));
    by_name
        .execute(("my book".to_owned(),), db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let other_book = Book::find_by(Book::name.eq("my other book"), db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L112", &other_book);
}

// ---- bind_parameter_test.rb: the adapter's prepared-statement registry --------------------

#[tokio::test]
async fn bind_parameter__test_statement_cache() {
    if gap("prepared-statement-registry") {
        return;
    }
    unreachable!("known gap: prepared-statement-registry");
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_query_cache() {
    if gap("prepared-statement-registry") {
        return;
    }
    unreachable!("known gap: prepared-statement-registry");
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_find() {
    if gap("prepared-statement-registry") {
        return;
    }
    unreachable!("known gap: prepared-statement-registry");
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_find_by() {
    if gap("prepared-statement-registry") {
        return;
    }
    unreachable!("known gap: prepared-statement-registry");
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_in_clause() {
    if gap("prepared-statement-registry") {
        return;
    }
    unreachable!("known gap: prepared-statement-registry");
}

#[tokio::test]
async fn bind_parameter__test_statement_cache_with_sql_string_literal() {
    if gap("prepared-statement-registry") {
        return;
    }
    unreachable!("known gap: prepared-statement-registry");
}
