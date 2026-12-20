//! Unit H3 (D166): `Query::annotate` (Rails `annotate`, also as a relation scope) and
//! `Query::create_all` (Rails `relation.create([{..}, {..}])`). SQL snapshots for both
//! dialects; the behaviour runs on SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §72.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

#[model(table_name = "d166_nests")]
#[has_many(birds: Bird, foreign_key = nest_id)]
#[has_many(noted_birds: Bird, foreign_key = nest_id, scope = |q| q.annotate("that sing"))]
pub struct Nest {
    pub id: Id<Nest>,
    pub name: String,
}

#[model(table_name = "d166_birds")]
pub struct Bird {
    pub id: Id<Bird>,
    pub nest_id: Option<Id<Nest>>,
    pub name: String,
    pub color: Option<String>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE d166_nests (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE d166_birds (id INTEGER PRIMARY KEY AUTOINCREMENT, nest_id INTEGER, \
     name TEXT NOT NULL, color TEXT)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS d166_birds",
    "DROP TABLE IF EXISTS d166_nests",
    "CREATE TABLE d166_nests (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE d166_birds (id bigserial PRIMARY KEY, nest_id bigint, \
     name text NOT NULL, color text)",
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
fn annotate_renders_after_the_clauses_and_before_order() {
    snap(
        "no where",
        |d| Bird::query().select(Bird::id).annotate("foo").to_sql(d),
        r#"SELECT "d166_birds"."id" FROM "d166_birds" /* foo */"#,
        r#"SELECT "d166_birds"."id" FROM "d166_birds" /* foo */"#,
    );
    snap(
        "where, order, limit",
        |d| {
            Bird::query()
                .filter(Bird::name.eq("x"))
                .annotate("a")
                .annotate("b")
                .annotate("a")
                .order(Bird::id)
                .limit(2)
                .to_sql(d)
        },
        r#"SELECT "d166_birds"."id", "d166_birds"."nest_id", "d166_birds"."name", "d166_birds"."color" FROM "d166_birds" WHERE "d166_birds"."name" = ? /* a */ /* b */ ORDER BY "d166_birds"."id" ASC LIMIT ?"#,
        r#"SELECT "d166_birds"."id", "d166_birds"."nest_id", "d166_birds"."name", "d166_birds"."color" FROM "d166_birds" WHERE "d166_birds"."name" = $1 /* a */ /* b */ ORDER BY "d166_birds"."id" ASC LIMIT $2"#,
    );
}

#[test]
fn annotate_sanitizes_comment_delimiters() {
    let text = |note: &'static str, d| Bird::query().select(Bird::id).annotate(note).to_sql(d);
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        for (note, shown) in [
            ("*/foo/*", "* /foo/ *"),
            ("**//foo//**", "** //foo// **"),
            ("* *//foo//* *", "* * //foo// * *"),
            ("/* wrapped */", "wrapped"),
            ("/*+ hint */", "hint"),
        ] {
            let sql = text(note, d).unwrap();
            assert!(
                sql.ends_with(&format!("/* {shown} */")),
                "{note:?} on {d:?}: {sql}"
            );
        }
    }
}

#[test]
fn annotate_merges_without_repeats_and_scopes_a_relation() {
    snap(
        "merge",
        |d| {
            Bird::query()
                .annotate("a")
                .merge(Bird::query().annotate("a").annotate("b"))
                .select(Bird::id)
                .to_sql(d)
        },
        r#"SELECT "d166_birds"."id" FROM "d166_birds" /* a */ /* b */"#,
        r#"SELECT "d166_birds"."id" FROM "d166_birds" /* a */ /* b */"#,
    );
}

#[test]
fn a_relation_scope_annotates_the_read() {
    let nest = Nest {
        id: Id::new(7),
        name: "n".into(),
    };
    snap(
        "relation scope",
        |d| {
            nest.related(Nest::noted_birds)
                .select(Bird::id)
                .limit(1)
                .to_sql(d)
        },
        r#"SELECT "d166_birds"."id" FROM "d166_birds" WHERE "d166_birds"."nest_id" = ? /* that sing */ LIMIT ?"#,
        r#"SELECT "d166_birds"."id" FROM "d166_birds" WHERE "d166_birds"."nest_id" = $1 /* that sing */ LIMIT $2"#,
    );
}

#[test]
fn a_join_gets_no_comment() {
    snap(
        "join",
        |d| {
            Nest::query()
                .joins(Nest::noted_birds)
                .select(Nest::id)
                .to_sql(d)
        },
        r#"SELECT "d166_nests"."id" FROM "d166_nests" INNER JOIN "d166_birds" ON "d166_birds"."nest_id" = "d166_nests"."id""#,
        r#"SELECT "d166_nests"."id" FROM "d166_nests" INNER JOIN "d166_birds" ON "d166_birds"."nest_id" = "d166_nests"."id""#,
    );
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    let nest = Nest::new().set(Nest::name, "tree").create().on(db).await?;
    let other = Nest::new().set(Nest::name, "roof").create().on(db).await?;
    // `create_all` creates through the relation: the owner key and the `filter` value fill
    // every row, the given shape wins.
    let made = nest
        .related(Nest::birds)
        .filter(Bird::color.eq("blue"))
        .create_all([
            Bird::new().set(Bird::name, "first"),
            Bird::new().set(Bird::name, "second"),
        ])
        .on(db)
        .await?;
    assert_eq!(made.len(), 2);
    assert!(made
        .iter()
        .all(|b| b.nest_id == Some(nest.id) && b.color.as_deref() == Some("blue")));
    let mut names = nest
        .related(Nest::birds)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|b| (b.name, b.color))
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(
        names,
        [
            ("first".to_owned(), Some("blue".to_owned())),
            ("second".to_owned(), Some("blue".to_owned()))
        ]
    );
    assert_eq!(other.related(Nest::birds).count().on(db).await?, 0);
    // An empty list creates nothing.
    assert!(nest
        .related(Nest::birds)
        .create_all(std::iter::once(Bird::new().set(Bird::name, "x")).take(0))
        .on(db)
        .await?
        .is_empty());
    // The proxy form of `create_all`, over the owner key.
    let more = nest
        .assoc(Nest::birds)
        .create_all([
            Bird::new().set(Bird::name, "third"),
            Bird::new().set(Bird::name, "fourth"),
        ])
        .on(db)
        .await?;
    assert!(more.iter().all(|b| b.nest_id == Some(nest.id)));
    assert_eq!(nest.related(Nest::birds).count().on(db).await?, 4);
    // A preload reads through the relation scope, so its statement carries the comment;
    // the plain relation's does not.
    seen.lock().unwrap().clear();
    let nests = Nest::query()
        .includes(Nest::noted_birds)
        .all()
        .on(db)
        .await?;
    assert_eq!(nests.len(), 2);
    let preload = seen.lock().unwrap().clone();
    assert_eq!(
        preload
            .iter()
            .filter(|s| s.contains("/* that sing */"))
            .count(),
        1,
        "{preload:?}"
    );
    seen.lock().unwrap().clear();
    Nest::query().includes(Nest::birds).all().on(db).await?;
    assert!(seen.lock().unwrap().iter().all(|s| !s.contains("/*")));
    // A comment does not change what a statement reads.
    assert_eq!(nest.related(Nest::noted_birds).count().on(db).await?, 4);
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
        eprintln!("d166_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE d166_birds", "DROP TABLE d166_nests"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
