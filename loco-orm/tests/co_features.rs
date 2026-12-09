//! Unit CO (D924, D925): `insert_select(..).on_conflict_ignore()` and `delete_all` on a query
//! that carries a CTE. SQL snapshots on both dialects; behaviour on SQLite always and on
//! Postgres when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::sql::exists;
use loco_orm::{raw, Dialect};

#[model(table = "co_src")]
pub struct Src {
    pub id: Id<Src>,
    pub owner: i64,
    pub tag: i64,
}

#[model(table = "co_dst")]
pub struct Dst {
    pub id: Id<Dst>,
    pub owner: i64,
    pub tag: i64,
}

#[model(table = "co_ranked")]
pub struct Ranked {
    #[key]
    pub id: Id<Src>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE co_src (id INTEGER PRIMARY KEY AUTOINCREMENT, owner INTEGER NOT NULL, tag INTEGER NOT NULL)",
    "CREATE TABLE co_dst (id INTEGER PRIMARY KEY AUTOINCREMENT, owner INTEGER NOT NULL, tag INTEGER NOT NULL)",
    "CREATE UNIQUE INDEX co_dst_u ON co_dst (owner, tag)",
];

const POSTGRES_DDL: [&str; 5] = [
    "DROP TABLE IF EXISTS co_src",
    "DROP TABLE IF EXISTS co_dst",
    "CREATE TABLE co_src (id bigserial PRIMARY KEY, owner bigint NOT NULL, tag bigint NOT NULL)",
    "CREATE TABLE co_dst (id bigserial PRIMARY KEY, owner bigint NOT NULL, tag bigint NOT NULL)",
    "CREATE UNIQUE INDEX co_dst_u ON co_dst (owner, tag)",
];

fn ranked() -> Query<Ranked> {
    Query::<Ranked>::cte(Src::filter(Src::tag.gt(1)).select(Src::id))
}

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
fn insert_select_ignore_sql() {
    snap(
        "plain",
        |d| {
            Dst::insert_select(
                (Dst::owner, Dst::tag),
                Src::filter(Src::tag.gt(1)).select((Src::owner, Src::tag)),
            )
            .on_conflict_ignore()
            .to_sql(d)
        },
        r#"INSERT INTO "co_dst" ("owner", "tag") SELECT "co_src"."owner", "co_src"."tag" FROM "co_src" WHERE "co_src"."tag" > ? ON CONFLICT DO NOTHING"#,
        r#"INSERT INTO "co_dst" ("owner", "tag") SELECT "co_src"."owner", "co_src"."tag" FROM "co_src" WHERE "co_src"."tag" > $1 ON CONFLICT DO NOTHING"#,
    );
    snap(
        "ordered and limited",
        |d| {
            Dst::insert_select(
                (Dst::owner, Dst::tag),
                Src::query()
                    .order_by(Src::id.desc())
                    .limit(2)
                    .select((Src::owner, Src::tag)),
            )
            .on_conflict_ignore()
            .to_sql(d)
        },
        r#"INSERT INTO "co_dst" ("owner", "tag") SELECT "co_src"."owner", "co_src"."tag" FROM "co_src" ORDER BY "co_src"."id" DESC LIMIT ? ON CONFLICT DO NOTHING"#,
        r#"INSERT INTO "co_dst" ("owner", "tag") SELECT "co_src"."owner", "co_src"."tag" FROM "co_src" ORDER BY "co_src"."id" DESC LIMIT $1 ON CONFLICT DO NOTHING"#,
    );
}

async fn checks(db: &Db) -> Result<()> {
    for (owner, tag) in [(1, 1), (1, 2), (2, 1), (2, 3)] {
        Src::new().owner(owner).tag(tag).create(db).await?;
    }
    // The backfill runs twice: the second pass inserts nothing and does not fail.
    let copy = || {
        Dst::insert_select(
            (Dst::owner, Dst::tag),
            Src::query()
                .order_by(Src::id)
                .select((Src::owner, Src::tag)),
        )
        .on_conflict_ignore()
    };
    assert_eq!(copy().run(db).await?, 4);
    assert_eq!(copy().run(db).await?, 0);
    Src::new().owner(3).tag(1).create(db).await?;
    assert_eq!(copy().run(db).await?, 1);
    assert_eq!(Dst::query().count(db).await?, 5);
    // A join without a filter still parses ahead of `ON CONFLICT` on SQLite.
    let joined = Dst::insert_select(
        (Dst::owner, Dst::tag),
        Src::query()
            .join_on::<Dst, _, _>(Dst::owner.eq(Src::owner))
            .select((Src::owner, Src::tag)),
    )
    .on_conflict_ignore();
    assert_eq!(joined.run(db).await?, 0);
    // delete_all led by a CTE: the rows the CTE names go.
    let gone = Src::query()
        .with_cte(&ranked())
        .filter(Src::id.in_query(Ranked::query().select(Ranked::id)))
        .delete_all(db)
        .await?;
    assert_eq!(gone, 2);
    assert_eq!(Src::query().count(db).await?, 3);
    // A correlated filter against the CTE, and a limited query (key subselect).
    let more = Src::query()
        .with_cte(&ranked())
        .filter(exists(
            Ranked::query()
                .correlate::<Src>()
                .filter(Ranked::id.eq(Src::id)),
        ))
        .delete_all(db)
        .await?;
    assert_eq!(more, 0);
    let limited = Src::query()
        .with_cte(&Query::<Ranked>::cte(Src::query().select(Src::id)))
        .filter(Src::id.in_query(Ranked::query().select(Ranked::id)))
        .order_by(Src::id)
        .limit(1)
        .delete_all(db)
        .await?;
    assert_eq!(limited, 1);
    assert_eq!(Src::query().count(db).await?, 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run(&db).await?;
    }
    checks(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("co_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run(&db).await?;
    }
    checks(&db).await?;
    raw::execute("DROP TABLE co_src").run(&db).await?;
    raw::execute("DROP TABLE co_dst").run(&db).await?;
    Ok(())
}
