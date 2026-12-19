//! D1046: `missing()` over a `has_many … through` chain is Rails' `where.missing`, a `LEFT JOIN`
//! along the whole chain with the last table's key `IS NULL`, so an owner with one dead-end path
//! is reported even if its other paths lead to a row. 1-, 2- and 3-hop chains, SQLite always and
//! Postgres when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ms_as")]
#[has_many(bs: Mb)]
#[has_many(cs: Mc, through = bs, source = cs)]
#[has_many(ds: Md, through = cs, source = ds)]
pub struct Ma {
    pub id: Id<Ma>,
    pub name: String,
}

#[model(table_name = "ms_bs")]
#[belongs_to(ma: Ma)]
#[has_many(cs: Mc)]
#[has_many(ds: Md, through = cs, source = ds)]
pub struct Mb {
    pub id: Id<Mb>,
    pub ma_id: Id<Ma>,
}

#[model(table_name = "ms_cs")]
#[belongs_to(mb: Mb)]
#[has_many(ds: Md)]
pub struct Mc {
    pub id: Id<Mc>,
    pub mb_id: Id<Mb>,
}

#[model(table_name = "ms_ds")]
#[belongs_to(mc: Mc)]
pub struct Md {
    pub id: Id<Md>,
    pub mc_id: Id<Mc>,
}

/// a1: full chain. a2: two b, one with a c with a d, one dead end at b. a3: b with a c with no d.
/// a4: no b at all.
const ROWS: [&str; 4] = [
    "INSERT INTO ms_as (id, name) VALUES (1,'a1'),(2,'a2'),(3,'a3'),(4,'a4')",
    "INSERT INTO ms_bs (id, ma_id) VALUES (1,1),(2,2),(3,2),(4,3)",
    "INSERT INTO ms_cs (id, mb_id) VALUES (1,1),(2,2),(3,4)",
    "INSERT INTO ms_ds (id, mc_id) VALUES (1,1),(2,2)",
];

async fn names(db: &Db, cond: Cond<Ma>) -> Result<Vec<String>> {
    Ma::filter(cond)
        .order(Ma::name)
        .select(Ma::name)
        .all()
        .on(db)
        .await
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl.iter().chain(ROWS.iter()) {
        raw::execute(statement).run().on(db).await?;
    }
    // One hop: NOT EXISTS, the same rows as the join.
    assert_eq!(names(db, Ma::bs.missing()).await?, ["a4"]);
    // Two hops (a -> b -> c): a2 has a b with no c, so it is missing though its other b has a c.
    assert_eq!(names(db, Ma::cs.missing()).await?, ["a2", "a4"]);
    // Three hops (a -> b -> c -> d): a2's second b is a dead end, a3's c has no d.
    assert_eq!(names(db, Ma::ds.missing()).await?, ["a2", "a3", "a4"]);
    // The link the other way: exists still answers "has any related row".
    assert_eq!(
        names(db, Ma::ds.exists()).await?,
        ["a1", "a2"].map(String::from)
    );
    // The join the Rails answer is defined by agrees (distinct, the join repeats a row).
    let joined: Vec<String> = Ma::query()
        .left_joins(Ma::ds)
        .filter(Md::id.is_null())
        .distinct()
        .order(Ma::name)
        .select(Ma::name)
        .all()
        .on(db)
        .await?;
    assert_eq!(joined, ["a2", "a3", "a4"]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE ms_as (id INTEGER PRIMARY KEY, name TEXT NOT NULL)",
            "CREATE TABLE ms_bs (id INTEGER PRIMARY KEY, ma_id INTEGER NOT NULL)",
            "CREATE TABLE ms_cs (id INTEGER PRIMARY KEY, mb_id INTEGER NOT NULL)",
            "CREATE TABLE ms_ds (id INTEGER PRIMARY KEY, mc_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("missing_through: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let tables = ["ms_ds", "ms_cs", "ms_bs", "ms_as"];
    for t in tables {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(&db)
            .await?;
    }
    run(
        &db,
        &[
            "CREATE TABLE ms_as (id bigint PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE ms_bs (id bigint PRIMARY KEY, ma_id bigint NOT NULL)",
            "CREATE TABLE ms_cs (id bigint PRIMARY KEY, mb_id bigint NOT NULL)",
            "CREATE TABLE ms_ds (id bigint PRIMARY KEY, mc_id bigint NOT NULL)",
        ],
    )
    .await?;
    for t in tables {
        raw::execute(&format!("DROP TABLE {t}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
