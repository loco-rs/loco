//! Unit SC (D193): `Clause::Annotate` (Rails `unscope(:annotate)`), `Query::having` over a query
//! that is not grouped, and `Grouped::unscope_group` (Rails `unscope(:group)`). SQL snapshots for
//! SQLite and Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL`
//! is set. `docs/guide/querying.md` §95 is `guide_unscope`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::{raw, sql, Clause, Dialect};

#[model(table_name = "sc_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub delta: i32,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE sc_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, delta INTEGER NOT NULL)"];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS sc_items",
    "CREATE TABLE sc_items (id bigserial PRIMARY KEY, name text NOT NULL, delta integer NOT NULL)",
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
fn unscope_sql() {
    snap(
        "annotated",
        |d| Item::query().annotate("unscope").to_sql(d),
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" /* unscope */"#,
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" /* unscope */"#,
    );
    snap(
        "unscope annotate",
        |d| {
            Item::query()
                .annotate("unscope")
                .unscope(Clause::Annotate)
                .to_sql(d)
        },
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items""#,
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items""#,
    );
    snap(
        "having then unscope having",
        |d| {
            Item::query()
                .having(Item::name.eq("a"))
                .unscope(Clause::Having)
                .to_sql(d)
        },
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items""#,
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items""#,
    );
    snap(
        "having over an ungrouped query",
        |d| Item::query().having(Item::name.eq("a")).to_sql(d),
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" HAVING "sc_items"."name" = ?"#,
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" HAVING "sc_items"."name" = $1"#,
    );
    snap(
        "unscope group",
        |d| {
            Item::query()
                .group(Item::name)
                .having(Item::name.eq("a"))
                .unscope_group()
                .to_sql(d)
        },
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" HAVING "sc_items"."name" = ?"#,
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" HAVING "sc_items"."name" = $1"#,
    );
    snap(
        "grouped unscope having",
        |d| {
            Item::query()
                .group(Item::name)
                .having(Item::name.eq("a"))
                .unscope(Clause::Having)
                .records()
                .to_sql(d)
        },
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" GROUP BY "sc_items"."name""#,
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" GROUP BY "sc_items"."name""#,
    );
    snap(
        "unscope Clause::Group",
        |d| {
            Item::query()
                .group(Item::name)
                .unscope(Clause::Group)
                .records()
                .to_sql(d)
        },
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items""#,
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items""#,
    );
}

/// Rails `unscope(:from)`, and `only` dropping the source it was not given (`values.slice`).
#[test]
fn unscope_from_sql() {
    let plain = r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items""#;
    let from = |d| Item::query().from_raw("sc_items /* src */").to_sql(d);
    let raw =
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM sc_items /* src */"#;
    snap("from_raw", from, raw, raw);
    let unscoped = |d| {
        Item::query()
            .from_raw("sc_items /* src */")
            .unscope(Clause::From)
            .to_sql(d)
    };
    snap("unscope from", unscoped, plain, plain);
    let only = |d| {
        Item::query()
            .from_raw("sc_items /* src */")
            .only([Clause::Where])
            .to_sql(d)
    };
    snap("only drops from", only, plain, plain);
}

#[test]
fn unscope_keeps_the_rest_sql() {
    snap(
        "unscope_group keeps filter and order",
        |d| {
            Item::filter(Item::delta.gt(0))
                .order(Item::id.desc())
                .group(Item::name)
                .unscope_group()
                .to_sql(d)
        },
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" WHERE "sc_items"."delta" > ? ORDER BY "sc_items"."id" DESC"#,
        r#"SELECT "sc_items"."id", "sc_items"."name", "sc_items"."delta" FROM "sc_items" WHERE "sc_items"."delta" > $1 ORDER BY "sc_items"."id" DESC"#,
    );
    // `only(..)` drops the notes unless `Annotate` is kept.
    for d in [Dialect::Sqlite, Dialect::Postgres] {
        let noted = || Item::query().annotate("n").order(Item::id.asc());
        assert!(noted().to_sql(d).unwrap().contains("/* n */"));
        assert!(!noted()
            .only([Clause::Order])
            .to_sql(d)
            .unwrap()
            .contains("/*"));
        assert!(noted()
            .only([Clause::Order, Clause::Annotate])
            .to_sql(d)
            .unwrap()
            .contains("/* n */"));
        // `unscope(Annotate)` removes the note from the statement.
        assert!(!noted()
            .unscope(Clause::Annotate)
            .to_sql(d)
            .unwrap()
            .contains("/*"));
    }
}

async fn guide_unscope(db: &Db) -> Result<()> {
    for (name, delta) in [("a", 5), ("b", -5), ("a", 1)] {
        Item::new()
            .set(Item::name, name)
            .set(Item::delta, delta)
            .create()
            .on(db)
            .await?;
    }
    // `unscope(Annotate)` takes the notes off the statement; the rows are the same.
    let plain = Item::query().order(Item::id.asc()).all().on(db).await?;
    let unannotated = Item::query()
        .annotate("note")
        .unscope(Clause::Annotate)
        .order(Item::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(unannotated, plain);
    // A `HAVING` over an ungrouped query is taken off with `unscope(Having)`: every row.
    let all = Item::query()
        .having(Item::name.eq("zzz"))
        .unscope(Clause::Having)
        .count()
        .on(db)
        .await?;
    assert_eq!(all, 3);
    // An ungrouped `HAVING` over an aggregate runs on both dialects (a non-aggregate one, as in
    // `Item.having("name = 'x'")`, is valid on SQLite and error 42803 on PostgreSQL).
    let counted: Vec<i64> = Item::query()
        .having(sql::count().gt(2))
        .select(sql::count())
        .all()
        .on(db)
        .await?;
    assert_eq!(counted, [3]);
    let none: Vec<i64> = Item::query()
        .having(sql::count().gt(5))
        .select(sql::count())
        .all()
        .on(db)
        .await?;
    assert!(none.is_empty());
    // `unscope_group` turns a grouped query back into rows.
    let rows = Item::query()
        .group(Item::name)
        .unscope_group()
        .order(Item::id.asc())
        .all()
        .on(db)
        .await?;
    assert_eq!(rows.len(), 3);
    // Merging a query that unscoped its notes takes the receiver's notes off too.
    let merged = Item::query()
        .annotate("left")
        .merge(Item::query().unscope(Clause::Annotate));
    assert_eq!(
        merged.to_sql(Dialect::Sqlite)?,
        Item::query().to_sql(Dialect::Sqlite)?
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_unscope(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sc_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_unscope(&db).await?;
    raw::execute("DROP TABLE sc_items").run().on(&db).await?;
    Ok(())
}
