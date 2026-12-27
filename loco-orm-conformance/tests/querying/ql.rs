//! Unit QL (D230): the annotate rows of `relation_test.rb`, `relation/or_test.rb` and
//! `scoping/named_scoping_test.rb`, the statement-cache rows of `statement_cache_test.rb` and
//! the `bind_parameter_test.rb` rows that look into the adapter's prepared-statement registry.
//!
//! `StatementCache.create(conn) { |params| .. }` is `loco_orm::statement_cache::StatementCache`:
//! the query is built once with typed slots, rendered once per dialect, and every `execute` sends
//! the same text with its own values.

use loco_orm::statement_cache::StatementCache;
use loco_orm_conformance::ar::assoc::t3::Topic;
use loco_orm_conformance::ar::mi::MiBook;
use loco_orm_conformance::ar::ql::{QlElectron, QlLiquid, QlMolecule};
use loco_orm_conformance::models::{Book, NumericData, Post};
use loco_orm_conformance::oracle::{check_match, check_random_differs, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;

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
    check(
        &format!("{key}/{inner}:assert_operator"),
        &matching(sql, pattern),
    );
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
    let (found, sql) = capture(post_one().annotate("foo").first().on(&tx)).await;
    queries_match("L352", 2, &sql, r"/\* foo \*/");
    check(
        "L352/0:assert",
        &found.unwrap_or_else(|e| panic!("first: {e}")),
    );
}

#[tokio::test]
async fn relation__test_relation_with_annotation_chains_sql_comments() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(post_one().annotate("foo").annotate("bar").first().on(&tx)).await;
    queries_match("L359", 2, &sql, r"/\* foo \*/ /\* bar \*/");
    check(
        "L359/0:assert",
        &found.unwrap_or_else(|e| panic!("first: {e}")),
    );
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
    let all_count = Post::query().all().on(&tx).await.unwrap().len();
    let (count, sql) = capture(Post::query().annotate("foo").count().on(&tx)).await;
    queries_match("L372", 3, &sql, r"/\* foo \*/");
    check("L372/0:assert_equal", &all_count);
    check(
        "L372/0:assert_equal",
        &count.unwrap_or_else(|e| panic!("count: {e}")),
    );
}

#[tokio::test]
async fn relation__test_relation_with_annotation_includes_comment_in_update_all_query() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let all_count = Post::query().all().on(&tx).await.unwrap().len();
    let (updated, sql) = capture(
        Post::query()
            .all_rows()
            .annotate("foo")
            .change()
            .set(Post::title, "Same title")
            .update_all()
            .on(&tx),
    )
    .await;
    queries_match("L380", 3, &sql, r"/\* foo \*/");
    check("L380/0:assert_equal", &all_count);
    check(
        "L380/0:assert_equal",
        &updated.unwrap_or_else(|e| panic!("update_all: {e}")),
    );
}

#[tokio::test]
async fn relation__test_relation_with_annotation_includes_comment_in_delete_all_query() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let all_count = Post::query().all().on(&tx).await.unwrap().len();
    let (deleted, sql) = capture(
        Post::query()
            .all_rows()
            .annotate("foo")
            .delete_all()
            .on(&tx),
    )
    .await;
    queries_match("L388", 3, &sql, r"/\* foo \*/");
    check("L388/0:assert_equal", &all_count);
    check(
        "L388/0:assert_equal",
        &deleted.unwrap_or_else(|e| panic!("delete_all: {e}")),
    );
}

#[tokio::test]
async fn relation__test_relation_without_annotation_does_not_include_an_empty_comment() {
    let cx = Cx::new(FIXTURES_POSTS).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(post_one().first().on(&tx)).await;
    check("L398", &!sql.statements.is_empty());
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
        &sql(Post::query()
            .annotate("foo")
            .or(Post::query().annotate("foo"))),
        r#""posts" /\* foo \*/\z"#,
    );
    check_match(
        "L163",
        &sql(Post::query()
            .annotate("foo")
            .or(Post::query().annotate("bar"))),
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

#[tokio::test]
async fn scoping__named_scoping__test_scope_with_annotation() {
    // `scope :including_annotate_in_scope, -> { annotate("from-scope") }`: a named scope is a
    // `Query<Topic>` builder here, so the scope is the `annotate` call itself.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let (scoped, sql) = capture(
        Topic::query()
            .annotate("from-scope")
            .order(Topic::id.asc())
            .all()
            .on(&tx),
    )
    .await;
    let scoped = scoped.unwrap_or_else(|e| panic!("scoped: {e}"));
    let _plain = Topic::query()
        .order(Topic::id.asc())
        .all()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("all: {e}"));
    queries_match("L624", 3, &sql, r"/\* from-scope \*/");
    check(
        "L624/0:assert_equal",
        &serde_json::Value::Array(
            scoped
                .iter()
                .map(loco_orm_conformance::ser::Ser::ser)
                .collect(),
        ),
    );
}

// ---- statement_cache_test.rb ----------------------------------------------------------

async fn book(db: &Db, name: &str, author_id: Option<i64>) -> Book {
    let mut book = Book::new().set(Book::name, name);
    if let Some(author_id) = author_id {
        book = book.set(Book::author_id, author_id);
    }
    book.create()
        .on(db)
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
    let found = cache
        .execute(("my book".to_owned(),))
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L26", &found[0].name);
    let found = cache
        .execute(("my other book".to_owned(),))
        .on(db)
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
    let cache =
        StatementCache::<Book, (Id<Book, i32>,)>::new(|(id,)| Book::filter(Book::id.eq(id)));
    let found = cache
        .execute((first.id,))
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L40", &found[0].name);
    let found = cache
        .execute((second.id,))
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L42", &found[0].name);
}

#[tokio::test]
async fn statement_cache__test_find_or_create_by() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    book(db, "my book", None).await;
    let a = Book::query()
        .find_or_create_by(Book::name.eq("my book"), Book::new())
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let b = Book::query()
        .find_or_create_by(Book::name.eq("my other book"), Book::new())
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L51", &a.0.name);
    check("L52", &b.0.name);
}

#[tokio::test]
async fn statement_cache__test_statement_cache_with_simple_statement() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let cache = StatementCache::<Book, ()>::new(|()| {
        Book::filter(Book::name.eq("my book")).filter(Book::author_id.gt(3_i64))
    });
    book(db, "my book", Some(4)).await;
    let books = cache
        .execute(())
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L63", &books[0].name);
}

#[tokio::test]
async fn statement_cache__test_statement_cache_with_complex_statement() {
    let cx = Cx::isolated(&[]).await;
    let db = cx.db();
    let cache = StatementCache::<QlLiquid, ()>::new(|()| {
        QlLiquid::query()
            .joins(QlLiquid::molecules)
            .joins(QlMolecule::electrons)
            .filter(QlMolecule::name.eq("dioxane") & QlElectron::name.eq("lepton"))
    });
    let salty = QlLiquid::new()
        .set(QlLiquid::name, "salty")
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let molecule = QlMolecule::new()
        .set(
            QlMolecule::liquid_id,
            i32::try_from(*salty.id.get()).unwrap(),
        )
        .set(QlMolecule::name, "dioxane")
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    QlElectron::new()
        .set(
            QlElectron::molecule_id,
            i32::try_from(*molecule.id.get()).unwrap(),
        )
        .set(QlElectron::name, "lepton")
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let liquids = cache
        .execute(())
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    check("L76", &liquids[0].name);
}

#[tokio::test]
async fn statement_cache__test_statement_cache_with_strictly_cast_attribute() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    NumericData::new()
        .set(NumericData::temperature, 1.5)
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create: {e}"));
    let found = NumericData::query()
        .find_by(NumericData::temperature.eq(1.5))
        .on(&tx)
        .await;
    check("L81", &found);
}

/// The Rails run's instant for this dialect: `Book` stamps `updated_on` as a date, and the
/// two recordings were made on different days (SQLite 2026-12-02, PostgreSQL 2026-12-05).
fn run_day() -> loco_orm::Timestamp {
    let secs = match OracleDialect::current() {
        OracleDialect::Postgres => 1_796_486_432,
        OracleDialect::Sqlite => 1_796_231_107,
    };
    loco_orm::Timestamp::from_timestamp(secs, 0).unwrap_or_default()
}

async fn mi_book(db: &Transaction<'_>, name: &str) -> MiBook {
    MiBook::new()
        .set(MiBook::name, name)
        .create()
        .on(db)
        .await
        .unwrap_or_else(|e| panic!("create book: {e}"))
}

#[tokio::test]
async fn statement_cache__test_statement_cache_values_differ() {
    // `Book` stamps `created_at`, `updated_at` and `updated_on` (`MiBook`: `UPDATED_AT` is a slice).
    let cx = Cx::at(&[], run_day()).await;
    let tx = cx.tx().await;
    let cache = StatementCache::<MiBook, ()>::new(|()| MiBook::filter(MiBook::name.eq("my book")));
    for _ in 0..3 {
        mi_book(&tx, "my book").await;
    }
    let first_books = cache
        .execute(())
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..3 {
        mi_book(&tx, "my book").await;
    }
    let additional_books = cache
        .execute(())
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let ids = |books: &[MiBook]| format!("{:?}", books.iter().map(|b| b.id).collect::<Vec<_>>());
    check_random_differs("L100", &ids(&first_books), &ids(&additional_books));
}

#[tokio::test]
async fn statement_cache__test_unprepared_statements_dont_share_a_cache_with_prepared_statements() {
    let cx = Cx::at(&[], run_day()).await;
    let tx = cx.tx().await;
    mi_book(&tx, "my book").await;
    mi_book(&tx, "my other book").await;
    let book = MiBook::filter(MiBook::name.eq("my book"))
        .take()
        .on(&tx)
        .await;
    let (other_book, sql) = capture(async {
        cx.db()
            .unprepared_statement(async {
                MiBook::filter(MiBook::name.eq("my other book"))
                    .take()
                    .on(&tx)
                    .await
            })
            .await
    })
    .await;
    // The unprepared lookup sends its value in the text, so it is not the prepared statement.
    let unprepared = matches!(&sql.statements[..], [one] if one.contains("'my other book'"));
    let id = |b: loco_orm::Result<Option<MiBook>>| format!("{:?}", b.unwrap().expect("a book").id);
    let book = id(book);
    let other_book = if unprepared {
        id(other_book)
    } else {
        book.clone()
    };
    check_random_differs("L112", &book, &other_book);
}

// ---- bind_parameter_test.rb: the adapter's prepared-statement registry --------------------
