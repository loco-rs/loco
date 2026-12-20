//! `Query::descendants_of` / `ancestors_of` (unit SR, D1964): a typed recursive-CTE tree walk
//! over a self-referencing table. SQLite always; Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` is `guide_tree`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "srt_groups")]
pub struct Grp {
    #[primary_key]
    pub code: String,
    pub parent: Option<String>,
    pub label: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE srt_groups (code TEXT PRIMARY KEY, parent TEXT, label TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS srt_groups",
    "CREATE TABLE srt_groups (code text PRIMARY KEY, parent text, label text NOT NULL)",
];

/// ALL > HW > (BOLT > M6, NUT), ALL > SW; OTHER stands alone.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (code, parent) in [
        ("ALL", None),
        ("HW", Some("ALL")),
        ("SW", Some("ALL")),
        ("BOLT", Some("HW")),
        ("NUT", Some("HW")),
        ("M6", Some("BOLT")),
        ("OTHER", None),
    ] {
        raw::execute(&format!(
            "INSERT INTO srt_groups (code, parent, label) VALUES ('{code}', {}, 'L-{code}')",
            parent.map_or_else(|| "NULL".to_owned(), |p| format!("'{p}'"))
        ))
        .run()
        .on(db)
        .await?;
    }
    Ok(())
}

/// `Group.self_and_descendants` / `self_and_ancestors`, composable with filter and order.
async fn guide_tree(db: &Db) -> Result<()> {
    let below: Vec<String> = Query::<Grp>::descendants_of(Grp::code, Grp::parent, "HW")
        .order(Grp::code)
        .select(Grp::code)
        .all()
        .on(db)
        .await?;
    assert_eq!(below, ["BOLT", "HW", "M6", "NUT"]);
    let up: Vec<String> = Query::<Grp>::ancestors_of(Grp::code, Grp::parent, "M6")
        .order(Grp::code)
        .select(Grp::code)
        .all()
        .on(db)
        .await?;
    assert_eq!(up, ["ALL", "BOLT", "HW", "M6"]);
    // Composes: a filter on the rows, and a count.
    let nuts = Query::<Grp>::descendants_of(Grp::code, Grp::parent, "ALL")
        .filter(Grp::label.like("L-N%"))
        .count()
        .on(db)
        .await?;
    assert_eq!(nuts, 1);
    // A leaf walks down to itself; a missing root walks to nothing.
    assert_eq!(
        Query::<Grp>::descendants_of(Grp::code, Grp::parent, "M6")
            .count()
            .on(db)
            .await?,
        1
    );
    assert_eq!(
        Query::<Grp>::descendants_of(Grp::code, Grp::parent, "NOPE")
            .count()
            .on(db)
            .await?,
        0
    );
    Ok(())
}

/// A cycle ends (the walk is a `UNION`).
async fn cycle_ends(db: &Db) -> Result<()> {
    raw::execute("UPDATE srt_groups SET parent = 'M6' WHERE code = 'ALL'")
        .run()
        .on(db)
        .await?;
    let all = Query::<Grp>::descendants_of(Grp::code, Grp::parent, "ALL")
        .count()
        .on(db)
        .await?;
    assert_eq!(all, 6);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_tree(db).await?;
    cycle_ends(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sr_tree: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE srt_groups").run().on(&db).await?;
    Ok(())
}
