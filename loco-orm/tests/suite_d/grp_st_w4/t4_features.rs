//! Through collections of unit T4 (D179): a join row stores the column the source `belongs_to`
//! references (`primary_key = name`), and a relation's scope replaces the target's default-scope
//! condition on the same column (Rails `scope.merge!`). SQL snapshots for SQLite and Postgres; the
//! behaviour runs against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §82 is `guide_through_keys`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "t4_writers")]
#[has_many(marks: Mark, foreign_key = writer_id)]
#[has_many(topics: Topic, through = marks, source = topic)]
pub struct Writer {
    pub id: Id<Writer>,
    pub name: String,
}

#[model(table_name = "t4_topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub name: String,
}

/// `belongs_to :topic, foreign_key: :topic_name, primary_key: :name`.
#[model(table_name = "t4_marks")]
#[belongs_to(topic: Topic, foreign_key = topic_name, primary_key = name)]
pub struct Mark {
    pub id: Id<Mark>,
    pub writer_id: Id<Writer>,
    pub topic_name: String,
}

#[model(table_name = "t4_entries", default_scope = skimmers_only)]
pub struct Entry {
    pub id: Id<Entry>,
    pub board_id: i64,
    pub skimmer: bool,
}

fn skimmers_only(q: Query<Entry>) -> Query<Entry> {
    q.filter(Entry::skimmer.eq(true))
}

#[model(table_name = "t4_boards")]
#[has_many(entries: Entry, foreign_key = board_id)]
#[has_many(all_entries: Entry, foreign_key = board_id, scope = |q| q.rewhere(Entry::skimmer.in_list([true, false])))]
pub struct Board {
    pub id: Id<Board>,
    pub name: String,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE t4_writers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE t4_topics (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE t4_marks (id INTEGER PRIMARY KEY AUTOINCREMENT, writer_id INTEGER NOT NULL, topic_name TEXT NOT NULL)",
    "CREATE TABLE t4_boards (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
];
const SQLITE_DDL_ENTRIES: &str =
    "CREATE TABLE t4_entries (id INTEGER PRIMARY KEY AUTOINCREMENT, board_id INTEGER NOT NULL, skimmer INTEGER NOT NULL)";

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS t4_writers",
    "DROP TABLE IF EXISTS t4_topics",
    "DROP TABLE IF EXISTS t4_marks",
    "DROP TABLE IF EXISTS t4_boards",
    "DROP TABLE IF EXISTS t4_entries",
    "CREATE TABLE t4_writers (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE t4_topics (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE t4_marks (id bigserial PRIMARY KEY, writer_id bigint NOT NULL, topic_name text NOT NULL)",
    "CREATE TABLE t4_boards (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE t4_entries (id bigserial PRIMARY KEY, board_id bigint NOT NULL, skimmer boolean NOT NULL)",
];

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    });
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn relation_scope_over_default_scope_sql() {
    let board = Board {
        id: Id::new(1),
        name: "b".into(),
    };
    // The relation's own `skimmer` condition replaces the default scope's.
    snap(
        "rewhere over a default scope",
        |d| board.related(Board::all_entries).to_sql(d),
        r#"SELECT "t4_entries"."id", "t4_entries"."board_id", "t4_entries"."skimmer" FROM "t4_entries" WHERE "t4_entries"."board_id" = ? AND "t4_entries"."skimmer" IN (?, ?)"#,
        r#"SELECT "t4_entries"."id", "t4_entries"."board_id", "t4_entries"."skimmer" FROM "t4_entries" WHERE "t4_entries"."board_id" = $1 AND "t4_entries"."skimmer" IN ($2, $3)"#,
    );
    // The plain relation keeps the default scope.
    snap(
        "default scope on a plain relation",
        |d| board.related(Board::entries).to_sql(d),
        r#"SELECT "t4_entries"."id", "t4_entries"."board_id", "t4_entries"."skimmer" FROM "t4_entries" WHERE "t4_entries"."skimmer" = ? AND "t4_entries"."board_id" = ?"#,
        r#"SELECT "t4_entries"."id", "t4_entries"."board_id", "t4_entries"."skimmer" FROM "t4_entries" WHERE "t4_entries"."skimmer" = $1 AND "t4_entries"."board_id" = $2"#,
    );
}

async fn guide_through_keys(db: &Db) -> Result<()> {
    // A through writer stores the column the source `belongs_to` references.
    let writer = Writer::new().set(Writer::name, "w").create().on(db).await?;
    let made = writer
        .assoc(Writer::topics)
        .create(Topic::new().set(Topic::name, "Primary"))
        .on(db)
        .await?;
    let link = Mark::query()
        .filter(Mark::writer_id.eq(writer.id))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        link.iter()
            .map(|m| m.topic_name.clone())
            .collect::<Vec<_>>(),
        vec!["Primary".to_owned()]
    );
    let general = Topic::new()
        .set(Topic::name, "General")
        .create()
        .on(db)
        .await?;
    writer.assoc(Writer::topics).push(&general).on(db).await?;
    let mut names: Vec<String> = writer
        .related(Writer::topics)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|t| t.name)
        .collect();
    names.sort();
    assert_eq!(names, vec!["General".to_owned(), "Primary".to_owned()]);
    // `delete` and `replace` look the join rows up by the same column.
    writer.assoc(Writer::topics).delete(&made).on(db).await?;
    assert_eq!(writer.related(Writer::topics).count().on(db).await?, 1);
    writer.assoc(Writer::topics).replace(&[made]).on(db).await?;
    let after: Vec<String> = writer
        .related(Writer::topics)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|t| t.name)
        .collect();
    assert_eq!(after, vec!["Primary".to_owned()]);

    // A relation scope replaces the default scope's condition on the same column.
    let board = Board::new().set(Board::name, "b").create().on(db).await?;
    Entry::new()
        .set(Entry::board_id, *board.id.get())
        .set(Entry::skimmer, true)
        .create()
        .on(db)
        .await?;
    Entry::new()
        .set(Entry::board_id, *board.id.get())
        .set(Entry::skimmer, false)
        .create()
        .on(db)
        .await?;
    assert_eq!(board.related(Board::entries).count().on(db).await?, 1);
    assert_eq!(board.related(Board::all_entries).count().on(db).await?, 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    raw::execute(SQLITE_DDL_ENTRIES).run().on(&db).await?;
    guide_through_keys(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("t4_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_through_keys(&db).await?;
    for table in [
        "t4_writers",
        "t4_topics",
        "t4_marks",
        "t4_boards",
        "t4_entries",
    ] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
