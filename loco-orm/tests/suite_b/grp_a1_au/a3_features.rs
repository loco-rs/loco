//! Query features of D81: SQL snapshots for SQLite and Postgres, and the same
//! constructs run against SQLite always and Postgres when `ORM_PG_URL` is set. The
//! example of `docs/guide/querying.md` §33 is `guide_widening`, verbatim. The
//! compile-time halves are `tests/ui/a3_*.rs`.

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
use loco_orm::sql::*;
use loco_orm::Dialect;

#[model(table_name = "a3_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub price: i32,
    pub karma: Option<i64>,
}

/// Every column but the key has a default, so a row can be written with none set.
#[model(table_name = "a3_ticks")]
pub struct Tick {
    pub id: Id<Tick>,
    #[column(default)]
    pub ticks: i32,
    #[column(default)]
    pub label: Option<String>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE a3_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT NOT NULL, price INTEGER NOT NULL, karma BIGINT)",
    "CREATE TABLE a3_ticks (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     ticks INTEGER NOT NULL DEFAULT 7, label TEXT DEFAULT 'none')",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS a3_items",
    "DROP TABLE IF EXISTS a3_ticks",
    "CREATE TABLE a3_items (id bigserial PRIMARY KEY, name text NOT NULL, \
     price integer NOT NULL, karma bigint)",
    "CREATE TABLE a3_ticks (id bigserial PRIMARY KEY, \
     ticks integer NOT NULL DEFAULT 7, label text DEFAULT 'none')",
];

const COLS: &str = r#""a3_items"."id", "a3_items"."name", "a3_items"."price", "a3_items"."karma""#;

fn sql<F>(build: F) -> [String; 2]
where
    F: Fn(Dialect) -> Result<String>,
{
    [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(Error::Unsupported { feature, .. }) => format!("Unsupported: {feature}"),
        Err(other) => format!("error: {other}"),
    })
}

/// Both renderings of a statement; `{ITEM}` in the expectation is the plain select
/// of `Item`.
#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = sql(build);
    let item = format!(r#"SELECT {COLS} FROM "a3_items""#);
    let fill = |text: &str| text.replace("{ITEM}", &item);
    let (sqlite, postgres) = (fill(sqlite), fill(postgres));
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

async fn names(query: Query<Item>, db: &Db) -> Result<Vec<String>> {
    query.order(Item::id).select(Item::name).all().on(db).await
}

/// Tea (40, karma 1), Green tea (55, 5), Sencha (70, 9), Coffee (90, NULL); the
/// average price is 63.75 and the average karma is 5.
async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (name, price, karma) in [
        ("Tea", 40, Some(1)),
        ("Green tea", 55, Some(5)),
        ("Sencha", 70, Some(9)),
        ("Coffee", 90, None),
    ] {
        Item::new()
            .set(Item::name, name)
            .set(Item::price, price)
            .set(Item::karma, karma)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

// -- 1: an integer compared with a double -----------------------------------------

const MEAN: &str = r#"(SELECT CAST(AVG("a3_items"."price") AS DOUBLE PRECISION) FROM "a3_items")"#;

#[test]
fn widening_snapshots() {
    let mean = || Item::query().select(avg(Item::price)).scalar();
    let both = |text: &str| text.replace("{MEAN}", MEAN);
    snap(
        "integer column > average",
        |d| Item::filter(Item::price.gt(mean())).to_sql(d),
        &both(r#"{ITEM} WHERE "a3_items"."price" > {MEAN}"#),
        &both(r#"{ITEM} WHERE "a3_items"."price" > {MEAN}"#),
    );
    snap(
        "nullable integer column <= average",
        |d| Item::filter(Item::karma.le(mean())).to_sql(d),
        &both(r#"{ITEM} WHERE "a3_items"."karma" <= {MEAN}"#),
        &both(r#"{ITEM} WHERE "a3_items"."karma" <= {MEAN}"#),
    );
    snap(
        "ge and lt",
        |d| Item::filter(Item::price.ge(mean()) & Item::price.lt(mean())).to_sql(d),
        &both(r#"{ITEM} WHERE "a3_items"."price" >= {MEAN} AND "a3_items"."price" < {MEAN}"#),
        &both(r#"{ITEM} WHERE "a3_items"."price" >= {MEAN} AND "a3_items"."price" < {MEAN}"#),
    );
}

async fn widening_checks(db: &Db) -> Result<()> {
    let mean = || Item::query().select(avg(Item::price)).scalar();
    // 63.75: Sencha and Coffee are above it, Tea and Green tea below.
    assert_eq!(
        names(Item::filter(Item::price.gt(mean())), db).await?,
        ["Sencha", "Coffee"]
    );
    assert_eq!(
        names(Item::filter(Item::price.le(mean())), db).await?,
        ["Tea", "Green tea"]
    );
    // The same integer type on both sides still compares as before.
    let top = Item::query().select(max(Item::price)).scalar();
    assert_eq!(
        names(Item::filter(Item::price.ge(top)), db).await?,
        ["Coffee"]
    );
    // A NULL karma is neither above nor below.
    let karma = || Item::query().select(avg(Item::karma)).scalar();
    assert_eq!(
        names(Item::filter(Item::karma.gt(karma())), db).await?,
        ["Sencha"]
    );
    assert_eq!(
        names(Item::filter(Item::karma.lt(karma())), db).await?,
        ["Tea"]
    );
    guide_widening(db).await
}

/// docs/guide/querying.md §33.
async fn guide_widening(db: &Db) -> Result<()> {
    // Items dearer than the average price: an integer column against a `f64` subquery.
    let average = Item::query().select(avg(Item::price));
    let above = Item::filter(Item::price.gt(average.scalar()))
        .count()
        .on(db)
        .await?;
    assert_eq!(above, 2);
    Ok(())
}

// -- 2: a row of defaults ---------------------------------------------------------

async fn default_values_checks(db: &Db) -> Result<()> {
    // No column is set: `INSERT INTO "a3_ticks" DEFAULT VALUES` on both dialects. On
    // PostgreSQL it was `VALUES (DEFAULT)`, which names only the first column.
    let seen = capture_statements(db, || Tick::new().insert().on(db)).await?;
    assert_eq!(seen, [r#"INSERT INTO "a3_ticks" DEFAULT VALUES"#]);
    let only = Tick::query().sole().on(db).await?;
    assert_eq!((only.ticks, only.label.as_deref()), (7, Some("none")));
    Ok(())
}

/// The statements `run` sends, from the statement hook.
async fn capture_statements<F, Fut>(db: &Db, run: F) -> Result<Vec<String>>
where
    F: FnOnce() -> Fut,
    Fut: std::future::IntoFuture<Output = Result<u64>>,
{
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    let inserted = run().await?;
    assert_eq!(inserted, 1);
    let out = seen.lock().unwrap().clone();
    Ok(out)
}

// -- both dialects ---------------------------------------------------------------

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    widening_checks(db).await?;
    default_values_checks(db).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("a3_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE a3_items", "DROP TABLE a3_ticks"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
