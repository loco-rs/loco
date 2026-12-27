//! Relation composition: `abs(..)`, a merged query's `unscope`, `or` over
//! grouped queries, a lock that survives `merge`, and the query-cache switch that survives
//! `merge`. SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §77 is `guide_composition`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::sql::{abs, count, round};
use loco_orm::{raw, Clause, Dialect};

#[model(table_name = "r3_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub delta: i32,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE r3_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, delta INTEGER NOT NULL)"];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS r3_items",
    "CREATE TABLE r3_items (id bigserial PRIMARY KEY, name text NOT NULL, delta integer NOT NULL)",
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
fn round_sql() {
    snap(
        "round equality",
        |d| Item::filter(round(Item::delta, 2).eq(5)).to_sql(d),
        r#"SELECT "r3_items"."id", "r3_items"."name", "r3_items"."delta" FROM "r3_items" WHERE ROUND("r3_items"."delta", ?) = ?"#,
        r#"SELECT "r3_items"."id", "r3_items"."name", "r3_items"."delta" FROM "r3_items" WHERE ROUND("r3_items"."delta", $1) = $2"#,
    );
}

#[test]
fn abs_and_merge_unscope_sql() {
    snap(
        "abs equality",
        |d| Item::filter(abs(Item::delta).eq(5)).to_sql(d),
        r#"SELECT "r3_items"."id", "r3_items"."name", "r3_items"."delta" FROM "r3_items" WHERE ABS("r3_items"."delta") = ?"#,
        r#"SELECT "r3_items"."id", "r3_items"."name", "r3_items"."delta" FROM "r3_items" WHERE ABS("r3_items"."delta") = $1"#,
    );
    // A merged query that took its conditions off takes the left side's off too.
    snap(
        "merge of an unscoped query",
        |d| {
            Item::filter(Item::name.eq("a"))
                .merge(Item::query().unscope(Clause::Where))
                .to_sql(d)
        },
        r#"SELECT "r3_items"."id", "r3_items"."name", "r3_items"."delta" FROM "r3_items""#,
        r#"SELECT "r3_items"."id", "r3_items"."name", "r3_items"."delta" FROM "r3_items""#,
    );
    snap(
        "or of grouped queries",
        |d| {
            let groups = || Item::query().group(Item::name);
            let q = groups()
                .having(count().gt(1))
                .or(groups().having(Item::name.starts_with("a")))
                .select((Item::name, count()));
            q.to_sql(d)
        },
        r#"SELECT "r3_items"."name", COUNT(*) FROM "r3_items" GROUP BY "r3_items"."name" HAVING ((COUNT(*)) > ? OR ifnull(substr(CAST("r3_items"."name" AS BLOB), ?, length(?)), CAST("r3_items"."name" AS BLOB)) = ?)"#,
        r#"SELECT "r3_items"."name", COUNT(*) FROM "r3_items" GROUP BY "r3_items"."name" HAVING ((COUNT(*)) > $1 OR left("r3_items"."name", length($2)) = $3)"#,
    );
}

async fn guide_composition(db: &Db) -> Result<()> {
    for (name, delta) in [("a", 5), ("b", -5), ("c", 3), ("a", 1)] {
        Item::new()
            .set(Item::name, name)
            .set(Item::delta, delta)
            .create()
            .on(db)
            .await?;
    }
    // `round` to zero digits keeps whole numbers: every row matches its own value.
    assert_eq!(
        Item::filter(round(Item::delta, 0).eq(5))
            .count()
            .on(db)
            .await?,
        1
    );
    // `abs` reads the magnitude: both signs match.
    let mut deltas: Vec<i32> = Item::filter(abs(Item::delta).eq(5))
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|i| i.delta)
        .collect();
    deltas.sort_unstable();
    assert_eq!(deltas, [-5, 5]);
    // The merged query's `unscope(Where)` empties the left side's condition: every row.
    let merged = Item::filter(Item::name.eq("a")).merge(Item::query().unscope(Clause::Where));
    assert_eq!(merged.count().on(db).await?, 4);
    // Without the unscope the merge keeps both conditions.
    let kept = Item::filter(Item::name.eq("a")).merge(Item::filter(Item::delta.eq(5)));
    assert_eq!(kept.count().on(db).await?, 1);
    // `or` over two groupings: names seen more than once, or starting with `b`.
    let groups = || Item::query().group(Item::name);
    let mut names: Vec<(String, i64)> = groups()
        .having(count().gt(1))
        .or(groups().having(Item::name.starts_with("b")))
        .select((Item::name, count()))
        .all()
        .on(db)
        .await?;
    names.sort();
    assert_eq!(names, [("a".to_owned(), 2), ("b".to_owned(), 1)]);
    // The cache switch survives a merge.
    assert!(Item::query()
        .merge(Item::query().skip_query_cache())
        .skips_query_cache());
    assert!(!Item::query().merge(Item::query()).skips_query_cache());
    // A lock set before `merge` is still there after it.
    let locked = Item::query().lock().merge(Item::query().limit(2));
    assert!(locked.locked());
    Ok(())
}

#[test]
fn locked_merge_sql() {
    snap(
        "lock survives merge",
        |d| Item::query().lock().merge(Item::query().limit(2)).to_sql(d),
        r#"SELECT "r3_items"."id", "r3_items"."name", "r3_items"."delta" FROM "r3_items" LIMIT ?"#,
        r#"SELECT "r3_items"."id", "r3_items"."name", "r3_items"."delta" FROM "r3_items" LIMIT $1 FOR UPDATE"#,
    );
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_composition(&db).await
}

/// `starts_with` / `ends_with` compare bytes on SQLite: a NUL inside the value or the pattern
/// does not cut either short, and a multi-byte character still matches whole.
#[tokio::test]
async fn sqlite_affix_with_nul() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    for name in ["a\0b", "a", "\u{e9}t\u{e9}"] {
        Item::new()
            .set(Item::name, name)
            .set(Item::delta, 0)
            .create()
            .on(&db)
            .await?;
    }
    for (cond, want) in [
        (Item::name.starts_with("a\0b"), vec!["a\0b"]),
        (Item::name.ends_with("a\0b"), vec!["a\0b"]),
        (Item::name.ends_with("\0b"), vec!["a\0b"]),
        (Item::name.starts_with("a"), vec!["a\0b", "a"]),
        (Item::name.ends_with("t\u{e9}"), vec!["\u{e9}t\u{e9}"]),
    ] {
        let mut got: Vec<String> = Item::filter(cond)
            .all()
            .on(&db)
            .await?
            .into_iter()
            .map(|i| i.name)
            .collect();
        got.sort();
        let mut want: Vec<String> = want.into_iter().map(str::to_owned).collect();
        want.sort();
        assert_eq!(got, want);
    }
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("r3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_composition(&db).await?;
    raw::execute("DROP TABLE r3_items").run().on(&db).await?;
    Ok(())
}
