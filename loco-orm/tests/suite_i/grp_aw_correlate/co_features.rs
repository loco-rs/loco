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
use loco_orm::{raw, Dialect};

#[model(table_name = "co_src")]
pub struct Src {
    pub id: Id<Src>,
    pub owner: i64,
    pub tag: i64,
}

#[model(table_name = "co_dst")]
pub struct Dst {
    pub id: Id<Dst>,
    pub owner: i64,
    pub tag: i64,
}

#[model(table_name = "co_ranked")]
pub struct Ranked {
    #[primary_key]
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
                    .order(Src::id.desc())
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
        Src::new()
            .set(Src::owner, owner)
            .set(Src::tag, tag)
            .create()
            .on(db)
            .await?;
    }
    // The backfill runs twice: the second pass inserts nothing and does not fail.
    let copy = || {
        Dst::insert_select(
            (Dst::owner, Dst::tag),
            Src::query().order(Src::id).select((Src::owner, Src::tag)),
        )
        .on_conflict_ignore()
    };
    assert_eq!(copy().run().on(db).await?, 4);
    assert_eq!(copy().run().on(db).await?, 0);
    Src::new()
        .set(Src::owner, 3)
        .set(Src::tag, 1)
        .create()
        .on(db)
        .await?;
    assert_eq!(copy().run().on(db).await?, 1);
    assert_eq!(Dst::query().count().on(db).await?, 5);
    // A join without a filter still parses ahead of `ON CONFLICT` on SQLite.
    let joined = Dst::insert_select(
        (Dst::owner, Dst::tag),
        Src::query()
            .join_on::<Dst, _, _>(Dst::owner.eq(Src::owner))
            .select((Src::owner, Src::tag)),
    )
    .on_conflict_ignore();
    assert_eq!(joined.run().on(db).await?, 0);
    // Rails refuses delete_all on a relation with a CTE ("delete_all doesn't support with"):
    // nothing is sent and every row stays.
    let refused = Src::query()
        .with_cte(&ranked())
        .filter(Src::id.in_query(Ranked::query().select(Ranked::id)))
        .delete_all()
        .on(db)
        .await;
    assert!(
        matches!(refused, Err(Error::Unsupported { .. })),
        "{refused:?}"
    );
    assert_eq!(Src::query().count().on(db).await?, 5);
    // The same rows go through a plain subselect instead of a CTE.
    let gone = Src::filter(Src::id.in_query(Src::filter(Src::tag.gt(1)).select(Src::id)))
        .delete_all()
        .on(db)
        .await?;
    assert_eq!(gone, 2);
    assert_eq!(Src::query().count().on(db).await?, 3);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    checks(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("co_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    checks(&db).await?;
    raw::execute("DROP TABLE co_src").run().on(&db).await?;
    raw::execute("DROP TABLE co_dst").run().on(&db).await?;
    Ok(())
}
