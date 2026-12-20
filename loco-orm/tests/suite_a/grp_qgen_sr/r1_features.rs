//! Relation merging (D118): `merge`, `merge_joined`, `rewhere`, `only`, `and`, `or`.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §54 is `guide_merge`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::query::Clause;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "r1_writers")]
#[has_many(notes: Note)]
pub struct Writer {
    pub id: Id<Writer>,
    pub name: String,
}

#[model(table_name = "r1_notes")]
#[belongs_to(writer: Writer)]
pub struct Note {
    pub id: Id<Note>,
    pub writer_id: Id<Writer>,
    pub title: String,
    pub score: i64,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE r1_writers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE r1_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     writer_id INTEGER NOT NULL REFERENCES r1_writers(id), title TEXT NOT NULL, score BIGINT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS r1_notes",
    "DROP TABLE IF EXISTS r1_writers",
    "CREATE TABLE r1_writers (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE r1_notes (id bigserial PRIMARY KEY, \
     writer_id bigint NOT NULL REFERENCES r1_writers(id), title text NOT NULL, score bigint NOT NULL)",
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

const HEAD: &str = r#"SELECT "r1_notes"."id", "r1_notes"."writer_id", "r1_notes"."title", "r1_notes"."score" FROM "r1_notes""#;

/// Snapshot on both dialects; `?` is SQLite's placeholder, `$n` Postgres'.
#[allow(
    clippy::format_push_string,
    reason = "test-only string building; fmt::Write would add an import for no gain"
)]
#[track_caller]
fn snap_q<F>(name: &str, build: F, tail: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    #[allow(clippy::explicit_counter_loop)]
    let number = |t: &str| {
        let mut out = String::new();
        for (n, part) in t.split('?').enumerate() {
            if n > 0 {
                out.push_str(&format!("${n}"));
            }
            out.push_str(part);
        }
        out
    };
    let sqlite = format!("{HEAD}{tail}");
    snap(name, build, &sqlite, &number(&sqlite));
}

#[test]
fn merge_replaces_conditions_on_the_same_column() {
    // Rails `where(score: 1).merge(where(score: 2))`: the later equality on the column wins.
    snap_q(
        "merge equality",
        |d| {
            Note::filter(Note::score.eq(1))
                .order(Note::id.asc())
                .merge(Note::filter(Note::score.eq(2)))
                .to_sql(d)
        },
        r#" WHERE "r1_notes"."score" = ? ORDER BY "r1_notes"."id" ASC"#,
    );
    // `IN` tests the same subject; other columns are kept.
    snap_q(
        "merge in",
        |d| {
            Note::filter(Note::title.eq("a"))
                .filter(Note::score.eq(1))
                .merge(Note::filter(Note::score.in_list([2, 3])))
                .to_sql(d)
        },
        r#" WHERE "r1_notes"."title" = ? AND "r1_notes"."score" IN (?, ?)"#,
    );
    snap_q(
        "rewhere",
        |d| {
            Note::filter(Note::score.eq(1))
                .rewhere(Note::score.eq(9))
                .to_sql(d)
        },
        r#" WHERE "r1_notes"."score" = ?"#,
    );
}

#[test]
fn merge_through_a_join_and_only() {
    snap(
        "merge_joined",
        |d| {
            Note::query()
                .joins(Note::writer)
                .filter(Note::score.eq(1))
                .merge_joined(Writer::filter(Writer::name.eq("Bob")))
                .to_sql(d)
        },
        &format!(
            r#"{HEAD} INNER JOIN "r1_writers" ON "r1_writers"."id" = "r1_notes"."writer_id" WHERE "r1_notes"."score" = ? AND "r1_writers"."name" = ?"#
        ),
        &format!(
            r#"{HEAD} INNER JOIN "r1_writers" ON "r1_writers"."id" = "r1_notes"."writer_id" WHERE "r1_notes"."score" = $1 AND "r1_writers"."name" = $2"#
        ),
    );
    snap_q(
        "only",
        |d| {
            Note::filter(Note::score.eq(1))
                .order(Note::id.asc())
                .limit(2)
                .only([Clause::Where])
                .to_sql(d)
        },
        r#" WHERE "r1_notes"."score" = ?"#,
    );
}

#[test]
fn or_keeps_common_terms_and_rejects_structural_differences() {
    snap_q(
        "or",
        |d| {
            Note::filter(Note::title.eq("a"))
                .filter(Note::score.eq(1))
                .or(Note::filter(Note::title.eq("a")).filter(Note::score.eq(2)))
                .to_sql(d)
        },
        r#" WHERE "r1_notes"."title" = ? AND ("r1_notes"."score" = ? OR "r1_notes"."score" = ?)"#,
    );
    snap(
        "or distinct",
        |d| Note::query().distinct().or(Note::query()).to_sql(d),
        "error: configuration: Relation passed to #or must be structurally compatible. Incompatible values: [:distinct]",
        "error: configuration: Relation passed to #or must be structurally compatible. Incompatible values: [:distinct]",
    );
}

/// Two writers, three notes.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ann = Writer::new()
        .set(Writer::name, "Ann")
        .create()
        .on(db)
        .await?;
    let bob = Writer::new()
        .set(Writer::name, "Bob")
        .create()
        .on(db)
        .await?;
    for (w, title, score) in [(ann.id, "a", 1), (ann.id, "b", 2), (bob.id, "c", 3)] {
        Note::new()
            .set(Note::writer_id, w)
            .set(Note::title, title)
            .set(Note::score, score)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// Docs example: merge a scope of another model through a join.
async fn guide_merge(db: &Db) -> Result<()> {
    let bobs = Note::query()
        .joins(Note::writer)
        .merge_joined(Writer::filter(Writer::name.eq("Bob")))
        .all()
        .on(db)
        .await?;
    assert_eq!(bobs.len(), 1);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_merge(db).await?;
    let titles = |rows: Vec<Note>| rows.into_iter().map(|n| n.title).collect::<Vec<_>>();
    let in12 = || Note::filter(Note::score.in_list([1, 2])).order(Note::id.asc());
    // The later condition on the column replaces the earlier one.
    let merged = in12()
        .merge(Note::filter(Note::score.eq(2)))
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(merged), ["b"]);
    let merged = in12()
        .merge(Note::filter(Note::score.eq(3)))
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(merged), ["c"]);
    // `limit` of the other query wins, orders add up.
    let merged = Note::query()
        .order(Note::id.desc())
        .merge(Note::query().limit(1))
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(merged), ["c"]);
    let either = Note::filter(Note::score.eq(1))
        .or(Note::filter(Note::score.eq(3)))
        .order(Note::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(titles(either), ["a", "c"]);
    assert!(Note::query()
        .distinct()
        .or(Note::query())
        .all()
        .on(db)
        .await
        .is_err());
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
        eprintln!("r1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE r1_notes", "DROP TABLE r1_writers"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}

/// A scope is a function that merges another: Rails `scope :s, -> { merge(Note.high) }`.
#[test]
fn merged_scope_function() {
    fn high() -> Query<Note> {
        Note::filter(Note::score.gt(1))
    }
    fn calling_merge_at_first() -> Query<Note> {
        Note::query().merge(high())
    }
    snap_q(
        "scope function",
        |d| calling_merge_at_first().to_sql(d),
        r#" WHERE "r1_notes"."score" > ?"#,
    );
}

/// Merging a query of another model that matches nothing empties this one.
#[test]
fn merge_none_empties() {
    let query = Note::query().merge_none(&Writer::query().none());
    snap(
        "merge_none",
        |d| query.clone().to_sql(d),
        &format!("{HEAD} WHERE (1=0)"),
        &format!("{HEAD} WHERE (1=0)"),
    );
}
