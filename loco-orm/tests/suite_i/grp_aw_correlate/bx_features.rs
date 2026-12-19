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
#[model(table_name = "bx_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
}

#[model(table_name = "bx_authors")]
#[has_many(notes: Note, foreign_key = author_id, scope = |q| q.filter(Note::kind.eq("memo")))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "bx_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: i64,
    pub kind: String,
}

/// Rows tied on the first cursor column, unique on the pair (`unique (grp, seq)`).
#[model(table_name = "bx_ties")]
pub struct Tie {
    pub id: Id<Tie>,
    pub grp: i32,
    pub seq: i32,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE bx_books (author_id INTEGER NOT NULL, id INTEGER NOT NULL, title TEXT, PRIMARY KEY (author_id, id))",
    "CREATE TABLE bx_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE bx_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, kind TEXT NOT NULL)",
    "CREATE TABLE bx_ties (id INTEGER PRIMARY KEY AUTOINCREMENT, grp INTEGER NOT NULL, seq INTEGER NOT NULL)",
    "CREATE UNIQUE INDEX bx_ties_grp_seq ON bx_ties (grp, seq)",
];

const POSTGRES_DDL: [&str; 9] = [
    "DROP TABLE IF EXISTS bx_books",
    "CREATE TABLE bx_books (author_id integer NOT NULL, id integer NOT NULL, title text, PRIMARY KEY (author_id, id))",
    "DROP TABLE IF EXISTS bx_authors",
    "CREATE TABLE bx_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "DROP TABLE IF EXISTS bx_notes",
    "CREATE TABLE bx_notes (id bigserial PRIMARY KEY, author_id bigint NOT NULL, kind text NOT NULL)",
    "DROP TABLE IF EXISTS bx_ties",
    "CREATE TABLE bx_ties (id bigserial PRIMARY KEY, grp integer NOT NULL, seq integer NOT NULL)",
    "CREATE UNIQUE INDEX bx_ties_grp_seq ON bx_ties (grp, seq)",
];

const DIRECTIONS: [BatchOrder; 2] = [BatchOrder::Asc, BatchOrder::Desc];

async fn seed(db: &Db) -> Result<()> {
    Book::insert_all(
        [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)]
            .map(|(a, i)| Book::new().set(Book::author_id, a).set(Book::id, i)),
    )
    .run()
    .on(db)
    .await?;
    let david = Author::new()
        .set(Author::name, "David")
        .create()
        .on(db)
        .await?;
    let mary = Author::new()
        .set(Author::name, "Mary")
        .create()
        .on(db)
        .await?;
    for (author, kind) in [(&david, "memo"), (&david, "todo"), (&mary, "memo")] {
        Note::new()
            .set(Note::author_id, *author.id.get())
            .set(Note::kind, kind)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

fn keys(rows: &[Book]) -> Vec<(i32, i32)> {
    rows.iter().map(|b| (b.author_id, b.id)).collect()
}

/// `in_batches(order: [:asc, :desc])` and the bounds it puts on a composite key.
async fn guide_batches(db: &Db) -> Result<()> {
    // One direction per key column: `author_id` ascending, `id` descending.
    let mut walked = Vec::new();
    Book::query()
        .batch_size(2)
        .in_batches()
        .orders(DIRECTIONS)
        .each_record(async |book| {
            walked.push(book);
            Ok(())
        })
        .on(db)
        .await?;
    assert_eq!(keys(&walked), [(1, 3), (1, 2), (1, 1), (2, 2), (2, 1)]);

    // `start:` is inclusive and follows the walk's directions, as does `finish:`.
    let batches = Book::query()
        .batch_size(2)
        .in_batches()
        .orders(DIRECTIONS)
        .start((1, 2))
        .finish((2, 2))
        .load(true)
        .all()
        .on(db)
        .await?;
    let rows: Vec<Vec<(i32, i32)>> = batches.iter().map(|b| keys(b.rows().unwrap())).collect();
    assert_eq!(rows, [vec![(1, 2), (1, 1)], vec![(2, 2)]]);

    // A descending walk over every column.
    let first = Book::query()
        .batch_size(2)
        .in_batches()
        .order(BatchOrder::Desc)
        .load(true)
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(keys(first.rows().unwrap()), [(2, 2), (2, 1)]);

    // The wrong number of directions is refused before any statement.
    let refused = Book::query()
        .batch_size(2)
        .in_batches()
        .orders([BatchOrder::Asc, BatchOrder::Desc, BatchOrder::Asc])
        .all()
        .on(db)
        .await;
    assert_eq!(
        refused.unwrap_err().to_string(),
        "configuration: :order must be :asc or :desc or an array consisting of :asc or :desc, one per key column"
    );

    // `error_on_ignore`: a query with an order of its own is refused instead of reordered.
    let refused = Book::query()
        .order(Book::title)
        .batch_size(2)
        .in_batches()
        .error_on_ignore(true)
        .all()
        .on(db)
        .await;
    assert_eq!(
        refused.unwrap_err().to_string(),
        "configuration: Scoped order is ignored, use :cursor with :order to configure custom order."
    );
    let walked = Book::query()
        .order(Book::title)
        .batch_size(2)
        .in_batches()
        .all()
        .on(db)
        .await?;
    assert_eq!(walked.len(), 3);
    Ok(())
}

/// `Relation#explain`: `EXPLAIN for: <sql> [binds]`, then the database's plan, as each adapter
/// writes it (SQLite rows `id|parent|notused|detail`; PostgreSQL's pretty-printed `QUERY PLAN`).
async fn guide_explain(db: &Db) -> Result<()> {
    let text = Author::filter(Author::name.eq("David"))
        .explain()
        .on(db)
        .await?;
    let (header, plan) = text.split_once('\n').unwrap();
    let select = r#"SELECT "bx_authors"."id", "bx_authors"."name" FROM "bx_authors" WHERE "bx_authors"."name" = "#;
    match db.dialect() {
        Dialect::Sqlite => {
            assert_eq!(
                header,
                format!(r#"EXPLAIN for: {select}? [["$1", "David"]]"#)
            );
            let lines: Vec<&str> = plan.lines().collect();
            assert!(!lines.is_empty(), "{text}");
            for line in &lines {
                let parts: Vec<&str> = line.splitn(4, '|').collect();
                assert_eq!(parts.len(), 4, "{line}");
                assert!(
                    parts[..3].iter().all(|p| p.parse::<i64>().is_ok()),
                    "{line}"
                );
                assert!(parts[3].contains("bx_authors"), "{line}");
            }
            assert!(plan.ends_with('\n'));
        }
        _ => {
            assert_eq!(header, format!(r#"EXPLAIN {select}$1 [["$1", "David"]]"#));
            let lines: Vec<&str> = plan.lines().collect();
            // header, rule, one or more plan lines, footer
            assert!(lines.len() >= 4, "{text}");
            let body = &lines[2..lines.len() - 1];
            let widest = body
                .iter()
                .map(|l| l.len() - 1)
                .max()
                .unwrap()
                .max("QUERY PLAN".len());
            assert_eq!(lines[1], "-".repeat(widest + 2), "{text}");
            let pad = (widest + 2 - "QUERY PLAN".len()) / 2;
            assert_eq!(lines[0], format!("{}QUERY PLAN", " ".repeat(pad)), "{text}");
            assert!(body.iter().all(|l| l.starts_with(' ')), "{text}");
            let footer = if body.len() == 1 {
                "(1 row)".to_owned()
            } else {
                format!("({} rows)", body.len())
            };
            assert_eq!(lines[lines.len() - 1], footer, "{text}");
            assert!(plan.ends_with('\n'));
        }
    }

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
    let text = loco_orm::exec_explain(Dialect::Postgres, &queries, |sql, _| format!("plan {sql}"));
    assert_eq!(
        text,
        "EXPLAIN foo\nplan foo\nEXPLAIN bar [[\"wadus\", 1]]\nplan bar"
    );
    Ok(())
}

/// `find_in_batches` over a composite key: the same cursor chain, a limit below the batch
/// size, a limit that is not a multiple of it, and slices against rows with a direction per
/// column.
async fn composite_find_in_batches(db: &Db) -> Result<()> {
    let sizes = |slices: &[Vec<Book>]| slices.iter().map(Vec::len).collect::<Vec<_>>();
    let mut slices: Vec<Vec<Book>> = Vec::new();
    Book::query()
        .batch_size(2)
        .find_in_batches(async |rows| {
            slices.push(rows);
            Ok(())
        })
        .on(db)
        .await?;
    assert_eq!(sizes(&slices), [2, 2, 1]);
    let flat: Vec<(i32, i32)> = slices
        .iter()
        .flatten()
        .map(|b| (b.author_id, b.id))
        .collect();
    assert_eq!(flat, [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)]);
    for (limit, size, want) in [(2, 3, vec![2]), (3, 2, vec![2, 1]), (4, 2, vec![2, 2])] {
        let mut slices: Vec<Vec<Book>> = Vec::new();
        Book::query()
            .limit(limit)
            .batch_size(size)
            .find_in_batches(async |rows| {
                slices.push(rows);
                Ok(())
            })
            .on(db)
            .await?;
        assert_eq!(sizes(&slices), want, "limit {limit} of {size}");
    }
    // `each_record` and the slices of `all()` hand over the same rows, in the same order.
    let mut each = Vec::new();
    Book::query()
        .batch_size(2)
        .in_batches()
        .orders(DIRECTIONS)
        .each_record(async |b| {
            each.push((b.author_id, b.id));
            Ok(())
        })
        .on(db)
        .await?;
    let sliced: Vec<(i32, i32)> = Book::query()
        .batch_size(2)
        .in_batches()
        .orders(DIRECTIONS)
        .load(true)
        .all()
        .on(db)
        .await?
        .iter()
        .flat_map(|b| keys(b.rows().unwrap()))
        .collect();
    assert_eq!(each, sliced);
    assert_eq!(each, [(1, 3), (1, 2), (1, 1), (2, 2), (2, 1)]);
    // Loaded rows are sliced with no executor at all.
    let loaded = Book::query().load().on(db).await?;
    let by_hand: Vec<Vec<(i32, i32)>> = loaded
        .in_batches(2)
        .unwrap()
        .orders(DIRECTIONS)
        .start((1, 2))
        .all()
        .iter()
        .map(|b| keys(b))
        .collect();
    assert_eq!(by_hand, [vec![(1, 2), (1, 1)], vec![(2, 2), (2, 1)]]);
    Ok(())
}

/// A tuple cursor that is not the key, over a unique index whose first column repeats, with a
/// batch size that ends in the middle of a tie: no row is skipped or repeated, on the load
/// path and the range path, ascending and descending.
async fn tied_cursor(db: &Db) -> Result<()> {
    for (grp, seq) in [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)] {
        Tie::new()
            .set(Tie::grp, grp)
            .set(Tie::seq, seq)
            .create()
            .on(db)
            .await?;
    }
    db.clear_schema_cache();
    let asc = [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)];
    let desc = [(2, 2), (2, 1), (1, 3), (1, 2), (1, 1)];
    for (order, want) in [(BatchOrder::Asc, asc), (BatchOrder::Desc, desc)] {
        // size 2 ends the first batch between (1, 2) and (1, 3), the second between (2, 1) and (2, 2)
        let loaded = Tie::query()
            .batch_size(2)
            .in_batches()
            .cursor((Tie::grp, Tie::seq))
            .order(order)
            .load(true)
            .all()
            .on(db)
            .await?;
        let rows: Vec<Vec<(i32, i32)>> = loaded
            .iter()
            .map(|b| b.rows().unwrap().iter().map(|t| (t.grp, t.seq)).collect())
            .collect();
        assert_eq!(rows.concat(), want, "{order:?} load");
        assert_eq!(rows.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2, 1]);
        // The range path: each batch's relation reads exactly its own rows.
        let ranges = Tie::query()
            .batch_size(2)
            .in_batches()
            .cursor((Tie::grp, Tie::seq))
            .order(order)
            .all()
            .on(db)
            .await?;
        let mut seen = Vec::new();
        for batch in ranges {
            let mut rows = batch.all().on(db).await?;
            rows.sort_by_key(|t| (t.grp, t.seq));
            if order == BatchOrder::Desc {
                rows.reverse();
            }
            seen.extend(rows.iter().map(|t| (t.grp, t.seq)));
        }
        assert_eq!(seen, want, "{order:?} range");
    }
    // A start in the middle of a tie.
    let from_tie: Vec<(i32, i32)> = Tie::query()
        .batch_size(2)
        .in_batches()
        .cursor((Tie::grp, Tie::seq))
        .start((1, 2))
        .load(true)
        .all()
        .on(db)
        .await?
        .iter()
        .flat_map(|b| b.rows().unwrap().iter().map(|t| (t.grp, t.seq)))
        .collect();
    assert_eq!(from_tie, [(1, 2), (1, 3), (2, 1), (2, 2)]);
    Ok(())
}

/// `cursor:` columns: a unique index (or the primary key) makes a column a cursor; the
/// walk refuses any other, with Rails' message.
async fn custom_cursor(db: &Db) -> Result<()> {
    let refused = Author::query()
        .batch_size(1)
        .in_batches()
        .cursor(Author::name)
        .all()
        .on(db)
        .await;
    assert_eq!(
        refused.unwrap_err().to_string(),
        "configuration: :cursor must include a primary key or other unique column(s)"
    );
    // A tuple holding the primary key is a cursor; its start and finish are tuples.
    let names: Vec<String> = Author::query()
        .batch_size(1)
        .in_batches()
        .cursor((Author::name, Author::id))
        .order(BatchOrder::Desc)
        .load(true)
        .all()
        .on(db)
        .await?
        .iter()
        .flat_map(|b| b.rows().unwrap().iter().map(|a| a.name.clone()))
        .collect();
    assert_eq!(names, ["Mary", "David"]);
    raw::execute("CREATE UNIQUE INDEX bx_authors_name ON bx_authors (name)")
        .run()
        .on(db)
        .await?;
    db.clear_schema_cache();
    let from_mary: Vec<String> = Author::query()
        .batch_size(1)
        .in_batches()
        .cursor(Author::name)
        .start("Mary")
        .load(true)
        .all()
        .on(db)
        .await?
        .iter()
        .flat_map(|b| b.rows().unwrap().iter().map(|a| a.name.clone()))
        .collect();
    assert_eq!(from_mary, ["Mary"]);
    raw::execute("DROP INDEX bx_authors_name")
        .run()
        .on(db)
        .await?;
    db.clear_schema_cache();
    // `ActiveRecord.error_on_ignored_order`, as a default of the pool; a walk's own setting wins.
    db.set_error_on_ignored_order(true);
    let ordered = || {
        Author::query()
            .order(Author::name)
            .batch_size(1)
            .in_batches()
    };
    assert_eq!(
        ordered().all().on(db).await.unwrap_err().to_string(),
        "configuration: Scoped order is ignored, use :cursor with :order to configure custom order."
    );
    assert_eq!(
        ordered().error_on_ignore(false).all().on(db).await?.len(),
        2
    );
    db.set_error_on_ignored_order(false);
    assert_eq!(ordered().all().on(db).await?.len(), 2);
    Ok(())
}

/// A join and a bind inside `from_query` keep their place among the binds.
async fn from_with_join(db: &Db) -> Result<()> {
    let inner = Author::query()
        .joins(Author::notes)
        .filter(Author::name.eq("David"));
    let count = Author::query()
        .from_query(inner)
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .count()
        .on(db)
        .await?;
    assert_eq!(count, 1);
    let none = Author::query()
        .from_query(
            Author::query()
                .joins(Author::notes)
                .filter(Author::name.eq("Mary")),
        )
        .filter(Author::id.eq(Id::<Author>::new(1)))
        .count()
        .on(db)
        .await?;
    assert_eq!(none, 0);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    seed(db).await?;
    guide_batches(db).await?;
    cursor_sql(db).await?;
    guide_explain(db).await?;
    composite_find_in_batches(db).await?;
    custom_cursor(db).await?;
    tied_cursor(db).await?;
    from_with_join(db).await
}

/// The cursor condition Rails writes for a composite key: strict on every column but the last,
/// each column in its own direction (`author_id` ascending, `id` descending).
async fn cursor_sql(db: &Db) -> Result<()> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    Book::query()
        .batch_size(2)
        .in_batches()
        .orders(DIRECTIONS)
        .load(true)
        .each(async |_| Ok(()))
        .on(db)
        .await?;
    let statements = seen.lock().unwrap().clone();
    let p = |n: usize| match db.dialect() {
        Dialect::Sqlite => "?".to_owned(),
        _ => format!("${n}"),
    };
    let want = format!(
        r#"WHERE ("bx_books"."author_id" > {} OR ("bx_books"."author_id" = {} AND "bx_books"."id" < {})) ORDER BY "bx_books"."author_id" ASC, "bx_books"."id" DESC LIMIT {}"#,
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
    let Ok(url) = crate::common::pg_url() else {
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
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
