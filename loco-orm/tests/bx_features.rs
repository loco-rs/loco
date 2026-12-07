//! Unit BX (D236): batch walks with a direction per key column, composite `start` / `finish`,
//! the ignored-order warning and error, `Query::explain` and `exec_explain`, and a join and
//! binds inside a `from_query`. SQLite always, Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §129 is `guide_batches` and `guide_explain`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{BatchOrder, Dialect, ExplainBind, Value};

/// A book keyed by `(author_id, id)`.
#[model(table = "bx_books", key = (author_id, id))]
pub struct Book {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
}

#[model(table = "bx_authors")]
#[has_many(notes: Note, foreign_key = author_id, scope = |q| q.filter(Note::kind.eq("memo")))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table = "bx_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: i64,
    pub kind: String,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE bx_books (author_id INTEGER NOT NULL, id INTEGER NOT NULL, title TEXT, PRIMARY KEY (author_id, id))",
    "CREATE TABLE bx_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE bx_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, kind TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS bx_books",
    "CREATE TABLE bx_books (author_id integer NOT NULL, id integer NOT NULL, title text, PRIMARY KEY (author_id, id))",
    "DROP TABLE IF EXISTS bx_authors",
    "CREATE TABLE bx_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "DROP TABLE IF EXISTS bx_notes",
    "CREATE TABLE bx_notes (id bigserial PRIMARY KEY, author_id bigint NOT NULL, kind text NOT NULL)",
];

const DIRECTIONS: [BatchOrder; 2] = [BatchOrder::Asc, BatchOrder::Desc];

async fn seed(db: &Db) -> Result<()> {
    Book::insert_many(
        [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)].map(|(a, i)| Book::new().author_id(a).id(i)),
    )
    .run(db)
    .await?;
    let david = Author::new().name("David").create(db).await?;
    let mary = Author::new().name("Mary").create(db).await?;
    for (author, kind) in [(&david, "memo"), (&david, "todo"), (&mary, "memo")] {
        Note::new()
            .author_id(*author.id.get())
            .kind(kind)
            .create(db)
            .await?;
    }
    Ok(())
}

fn keys(rows: &[Book]) -> Vec<(i32, i32)> {
    rows.iter().map(|b| (b.author_id, b.id)).collect()
}

/// The walk's statements, as text.
fn sql_of<F: Fn(Dialect) -> Result<String>>(build: F) -> [String; 2] {
    [Dialect::Sqlite, Dialect::Postgres].map(|d| build(d).unwrap())
}

/// `in_batches(order: [:asc, :desc])` and the bounds it puts on a composite key.
async fn guide_batches(db: &Db) -> Result<()> {
    // One direction per key column: `author_id` ascending, `id` descending.
    let mut walked = Vec::new();
    Book::query()
        .in_batches(2)
        .orders(DIRECTIONS)
        .each_record(db, async |book| {
            walked.push(book);
            Ok(())
        })
        .await?;
    assert_eq!(keys(&walked), [(1, 3), (1, 2), (1, 1), (2, 2), (2, 1)]);

    // `start:` is inclusive and follows the walk's directions, as does `finish:`.
    let batches = Book::query()
        .in_batches(2)
        .orders(DIRECTIONS)
        .start((1, 2))
        .finish((2, 2))
        .load(true)
        .all(db)
        .await?;
    let rows: Vec<Vec<(i32, i32)>> = batches.iter().map(|b| keys(b.rows().unwrap())).collect();
    assert_eq!(rows, [vec![(1, 2), (1, 1)], vec![(2, 2)]]);

    // A descending walk over every column.
    let first = Book::query()
        .in_batches(2)
        .order(BatchOrder::Desc)
        .load(true)
        .first(db)
        .await?
        .unwrap();
    assert_eq!(keys(first.rows().unwrap()), [(2, 2), (2, 1)]);

    // The wrong number of directions is refused before any statement.
    let refused = Book::query()
        .in_batches(2)
        .orders([BatchOrder::Asc, BatchOrder::Desc, BatchOrder::Asc])
        .all(db)
        .await;
    assert!(matches!(refused, Err(Error::Configuration(_))));

    // `error_on_ignore`: a query with an order of its own is refused instead of reordered.
    let refused = Book::query()
        .order_by(Book::title)
        .in_batches(2)
        .error_on_ignore(true)
        .all(db)
        .await;
    assert!(matches!(refused, Err(Error::Configuration(_))));
    let walked = Book::query()
        .order_by(Book::title)
        .in_batches(2)
        .all(db)
        .await?;
    assert_eq!(walked.len(), 3);
    Ok(())
}

/// `Relation#explain`: `EXPLAIN for: <sql> [binds]`, then the database's plan.
async fn guide_explain(db: &Db) -> Result<()> {
    let text = Author::filter(Author::name.eq("David")).explain(db).await?;
    assert!(
        text.starts_with("EXPLAIN for: SELECT ") || text.starts_with("EXPLAIN SELECT "),
        "{text}"
    );
    assert!(text.contains(r#"[["$1", "David"]"#), "{text}");
    let plan = text.split_once('\n').unwrap().1;
    assert!(!plan.trim().is_empty(), "{text}");

    // The text Rails' `exec_explain` writes for statements and plans it is given.
    let queries = vec![
        ("foo".to_owned(), Vec::new()),
        (
            "bar".to_owned(),
            vec![ExplainBind::new("wadus", Value::I32(1))],
        ),
    ];
    let text = loco_orm::exec_explain(Dialect::Sqlite, &queries, |sql, _| format!("plan {sql}"));
    assert_eq!(
        text,
        "EXPLAIN for: foo\nplan foo\nEXPLAIN for: bar [[\"wadus\", 1]]\nplan bar"
    );
    Ok(())
}

/// A join and a bind inside `from_query` keep their place among the binds.
async fn from_with_join(db: &Db) -> Result<()> {
    let inner = Author::query()
        .join(Author::notes)
        .filter(Author::name.eq("David"));
    let count = Author::query()
        .from_query(inner)
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .count(db)
        .await?;
    assert_eq!(count, 1);
    let none = Author::query()
        .from_query(
            Author::query()
                .join(Author::notes)
                .filter(Author::name.eq("Mary")),
        )
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .count(db)
        .await?;
    assert_eq!(none, 0);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    seed(db).await?;
    guide_batches(db).await?;
    cursor_sql(db).await?;
    guide_explain(db).await?;
    from_with_join(db).await
}

/// The cursor condition Rails writes for a composite key: strict on every column but the last,
/// each column in its own direction (`author_id` ascending, `id` descending).
async fn cursor_sql(db: &Db) -> Result<()> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    Book::query()
        .in_batches(2)
        .orders(DIRECTIONS)
        .load(true)
        .each(db, async |_| Ok(()))
        .await?;
    let statements = seen.lock().unwrap().clone();
    let p = |n: usize| match db.dialect() {
        Dialect::Sqlite => "?".to_owned(),
        _ => format!("${n}"),
    };
    let want = format!(
        r#"WHERE "bx_books"."author_id" > {} OR ("bx_books"."author_id" = {} AND "bx_books"."id" < {}) ORDER BY "bx_books"."author_id" ASC, "bx_books"."id" DESC LIMIT {}"#,
        p(1),
        p(2),
        p(3),
        p(4)
    );
    assert!(
        statements.iter().any(|s| s.contains(&want)),
        "{statements:#?}"
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("bx_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE bx_books",
        "DROP TABLE bx_authors",
        "DROP TABLE bx_notes",
    ] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
