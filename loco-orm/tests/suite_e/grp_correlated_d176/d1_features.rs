//! Default scope and `unscope` (unit D1, D109): a scope declared on the model applies to
//! every select, count, `update_all`, `delete_all` and association load; `unscoped()` and
//! `unscope(..)` take it off. SQL snapshots for SQLite and Postgres; the behaviour runs
//! against SQLite always and Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md`
//! §48 is `guide_default_scope`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Clause;
use loco_orm::Dialect;

/// A shelf of notes; a note belongs to a shelf.
#[model(table_name = "d1_shelves")]
#[has_many(notes: Note)]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub name: String,
}

/// `default_scope { where(archived: false).order(:title) }` and an `all_queries` scope.
#[model(table_name = "d1_notes", default_scope = live, default_scope = by_title)]
#[belongs_to(shelf: Shelf)]
pub struct Note {
    pub id: Id<Note>,
    pub shelf_id: Id<Shelf>,
    pub title: String,
    pub archived: Option<bool>,
}

fn live(q: Query<Note>) -> Query<Note> {
    q.filter(Note::archived.eq(false))
}

fn by_title(q: Query<Note>) -> Query<Note> {
    q.order(Note::title.asc())
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE d1_shelves (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE d1_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shelf_id INTEGER NOT NULL REFERENCES d1_shelves(id), title TEXT NOT NULL, archived BOOLEAN)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS d1_notes",
    "DROP TABLE IF EXISTS d1_shelves",
    "CREATE TABLE d1_shelves (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE d1_notes (id bigserial PRIMARY KEY, \
     shelf_id bigint NOT NULL REFERENCES d1_shelves(id), title text NOT NULL, archived boolean)",
];

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    })
}

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn default_scope_is_in_every_select() {
    snap(
        "scoped select",
        |d| Note::query().to_sql(d),
        r#"SELECT "d1_notes"."id", "d1_notes"."shelf_id", "d1_notes"."title", "d1_notes"."archived" FROM "d1_notes" WHERE "d1_notes"."archived" = ? ORDER BY "d1_notes"."title" ASC"#,
        r#"SELECT "d1_notes"."id", "d1_notes"."shelf_id", "d1_notes"."title", "d1_notes"."archived" FROM "d1_notes" WHERE "d1_notes"."archived" = $1 ORDER BY "d1_notes"."title" ASC"#,
    );
}

#[test]
fn unscoped_and_unscope_take_it_off() {
    snap(
        "unscoped",
        |d| Note::unscoped().to_sql(d),
        r#"SELECT "d1_notes"."id", "d1_notes"."shelf_id", "d1_notes"."title", "d1_notes"."archived" FROM "d1_notes""#,
        r#"SELECT "d1_notes"."id", "d1_notes"."shelf_id", "d1_notes"."title", "d1_notes"."archived" FROM "d1_notes""#,
    );
    snap(
        "unscope order",
        |d| Note::query().unscope(Clause::Order).to_sql(d),
        r#"SELECT "d1_notes"."id", "d1_notes"."shelf_id", "d1_notes"."title", "d1_notes"."archived" FROM "d1_notes" WHERE "d1_notes"."archived" = ?"#,
        r#"SELECT "d1_notes"."id", "d1_notes"."shelf_id", "d1_notes"."title", "d1_notes"."archived" FROM "d1_notes" WHERE "d1_notes"."archived" = $1"#,
    );
    snap(
        "unscope column",
        |d| Note::query().unscope(Note::archived).to_sql(d),
        r#"SELECT "d1_notes"."id", "d1_notes"."shelf_id", "d1_notes"."title", "d1_notes"."archived" FROM "d1_notes" ORDER BY "d1_notes"."title" ASC"#,
        r#"SELECT "d1_notes"."id", "d1_notes"."shelf_id", "d1_notes"."title", "d1_notes"."archived" FROM "d1_notes" ORDER BY "d1_notes"."title" ASC"#,
    );
}

/// Two shelves; `Plan` and `Draft` live, `Old` archived.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let shelf = Shelf::new()
        .set(Shelf::name, "main")
        .create()
        .on(db)
        .await?;
    for (title, archived) in [("Plan", false), ("Old", true), ("Draft", false)] {
        Note::new()
            .set(Note::shelf_id, shelf.id)
            .set(Note::title, title)
            .set(Note::archived, archived)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

/// `Note.all` leaves the archived note out and sorts; `Note.unscoped` has all three.
async fn guide_default_scope(db: &Db) -> Result<()> {
    let titles = |rows: Vec<Note>| rows.into_iter().map(|n| n.title).collect::<Vec<_>>();
    assert_eq!(titles(Note::query().all().on(db).await?), ["Draft", "Plan"]);
    assert_eq!(Note::query().count().on(db).await?, 2);
    assert_eq!(Note::unscoped().count().on(db).await?, 3);
    assert_eq!(
        titles(Note::query().unscope(Note::archived).all().on(db).await?),
        ["Draft", "Old", "Plan"]
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_default_scope(db).await?;
    // An association load is scoped too.
    let shelf = Shelf::query().includes(Shelf::notes).sole().on(db).await?;
    assert_eq!(shelf.notes().len(), 2);
    // `update_all` and `delete_all` touch only what the scope leaves in.
    let changed = Note::query()
        .change()
        .set(Note::title, "Renamed")
        .update_all()
        .on(db)
        .await?;
    assert_eq!(changed, 2);
    assert_eq!(
        Note::unscoped()
            .filter(Note::title.eq("Old"))
            .count()
            .on(db)
            .await?,
        1
    );
    assert_eq!(Note::query().delete_all().on(db).await?, 2);
    assert_eq!(Note::unscoped().count().on(db).await?, 1);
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
        eprintln!("d1_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE d1_notes", "DROP TABLE d1_shelves"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
