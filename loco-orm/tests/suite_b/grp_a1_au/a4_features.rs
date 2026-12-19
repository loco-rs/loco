//! Features of D83/D84: `insert_select` and jsonb containment (`Json<T>` columns,
//! `.contains(doc)`). SQL snapshots for SQLite and Postgres, and the same statements
//! run against SQLite always and Postgres when `ORM_PG_URL` is set. The examples of
//! `docs/guide/querying.md` are `guide_*`. The compile-time half is `tests/ui/a4_*.rs`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::expr::upper;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use loco_orm::Json;
use serde_json::{json, Value as Doc};

#[model(table_name = "a4_drafts")]
pub struct Draft {
    pub id: Id<Draft>,
    pub name: String,
    pub qty: i32,
    pub note: Option<String>,
}

/// The target: the same shape, plus the managed timestamps.
#[model(table_name = "a4_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
    pub qty: i32,
    pub note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "a4_docs")]
pub struct DocRow {
    pub id: Id<DocRow>,
    pub label: String,
    pub body: Json<Doc>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE a4_drafts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT NOT NULL, qty INTEGER NOT NULL, note TEXT)",
    "CREATE TABLE a4_items (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT NOT NULL, qty INTEGER NOT NULL, note TEXT, \
     created_at TIMESTAMP NOT NULL, updated_at TIMESTAMP NOT NULL)",
    "CREATE TABLE a4_docs (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     label TEXT NOT NULL, body TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS a4_drafts",
    "DROP TABLE IF EXISTS a4_items",
    "DROP TABLE IF EXISTS a4_docs",
    "CREATE TABLE a4_drafts (id bigserial PRIMARY KEY, name text NOT NULL, \
     qty integer NOT NULL, note text)",
    "CREATE TABLE a4_items (id bigserial PRIMARY KEY, name text NOT NULL, \
     qty integer NOT NULL, note text, created_at timestamptz NOT NULL, \
     updated_at timestamptz NOT NULL)",
    "CREATE TABLE a4_docs (id bigserial PRIMARY KEY, label text NOT NULL, \
     body jsonb NOT NULL)",
];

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

// -- insert_select: SQL ---------------------------------------------------------

#[test]
fn insert_select_snapshots() {
    snap(
        "two columns, managed timestamps appended",
        |d| {
            Item::insert_select(
                (Item::name, Item::qty),
                Draft::filter(Draft::qty.gt(1)).select((Draft::name, Draft::qty)),
            )
            .to_sql(d)
        },
        r#"INSERT INTO "a4_items" ("name", "qty", "created_at", "updated_at") SELECT "a4_drafts"."name", "a4_drafts"."qty", ?, ? FROM "a4_drafts" WHERE "a4_drafts"."qty" > ?"#,
        r#"INSERT INTO "a4_items" ("name", "qty", "created_at", "updated_at") SELECT "a4_drafts"."name", "a4_drafts"."qty", $1, $2 FROM "a4_drafts" WHERE "a4_drafts"."qty" > $3"#,
    );
    snap(
        "an expression and a nullable column",
        |d| {
            Item::insert_select(
                (Item::name, Item::note),
                Draft::query().select((upper(Draft::name), Draft::note)),
            )
            .to_sql(d)
        },
        r#"INSERT INTO "a4_items" ("name", "note", "created_at", "updated_at") SELECT UPPER("a4_drafts"."name"), "a4_drafts"."note", ?, ? FROM "a4_drafts""#,
        r#"INSERT INTO "a4_items" ("name", "note", "created_at", "updated_at") SELECT UPPER("a4_drafts"."name"), "a4_drafts"."note", $1, $2 FROM "a4_drafts""#,
    );
}

#[test]
fn insert_select_refuses_a_column_named_twice() {
    let twice = Item::insert_select(
        (Item::name, Item::name),
        Draft::query().select((Draft::name, Draft::name)),
    );
    assert!(matches!(
        twice.to_sql(Dialect::Sqlite),
        Err(Error::Configuration(_))
    ));
}

#[test]
fn insert_select_of_the_empty_set_sends_nothing() {
    let none = Item::insert_select(
        Item::name,
        Draft::filter(Draft::qty.gt(1)).limit(0).select(Draft::name),
    );
    assert_eq!(none.to_sql(Dialect::Postgres).unwrap(), "");
}

// -- jsonb containment: SQL -----------------------------------------------------

#[test]
fn json_contains_snapshots() {
    snap(
        "contains",
        |d| {
            DocRow::filter(DocRow::body.contains(Json(json!({"a": 1}))))
                .select(DocRow::id)
                .to_sql(d)
        },
        "Unsupported: jsonb containment",
        r#"SELECT "a4_docs"."id" FROM "a4_docs" WHERE "a4_docs"."body" @> $1"#,
    );
}

// -- run ------------------------------------------------------------------------

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (name, qty, note) in [
        ("tea", 4, Some("green".to_owned())),
        ("coffee", 9, None),
        ("cocoa", 1, Some("hot".to_owned())),
    ] {
        Draft::new()
            .set(Draft::name, name)
            .set(Draft::qty, qty)
            .set(Draft::note, note)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

async fn insert_select_checks(db: &Db) -> Result<()> {
    // The rows with a quantity over one, copied in one statement.
    let copied = Item::insert_select(
        (Item::name, Item::qty, Item::note),
        Draft::filter(Draft::qty.gt(1)).order(Draft::id).select((
            Draft::name,
            Draft::qty,
            Draft::note,
        )),
    )
    .run()
    .on(db)
    .await?;
    assert_eq!(copied, 2);
    let rows = Item::query().order(Item::id).all().on(db).await?;
    let seen: Vec<_> = rows
        .iter()
        .map(|r| (r.name.as_str(), r.qty, r.note.as_deref()))
        .collect();
    assert_eq!(seen, [("tea", 4, Some("green")), ("coffee", 9, None)]);
    // The managed timestamps are the executor's now, the same on every copied row.
    assert_eq!(rows[0].created_at, rows[1].created_at);
    assert_eq!(rows[0].created_at, rows[0].updated_at);

    // An expression is fine as long as its type fits: the name, upper-cased.
    let more = Item::insert_select(
        (Item::name, Item::qty),
        Draft::filter(Draft::qty.eq(1)).select((upper(Draft::name), Draft::qty + 100)),
    )
    .run()
    .on(db)
    .await?;
    assert_eq!(more, 1);
    let last = Item::query().order(Item::id.desc()).first().on(db).await?;
    let last = last.expect("a row");
    assert_eq!(
        (last.name.as_str(), last.qty, last.note),
        ("COCOA", 101, None)
    );

    // Nothing selected, nothing inserted.
    let none = Item::insert_select(
        Item::name,
        Draft::filter(Draft::qty.gt(1000)).select(Draft::name),
    )
    .run()
    .on(db)
    .await?;
    assert_eq!(none, 0);
    assert_eq!(Item::query().count().on(db).await?, 3);

    // A transaction undoes it.
    let outcome = db
        .transaction(async |tx| {
            Item::insert_select(Item::name, Draft::query().select(Draft::name))
                .run()
                .on(tx)
                .await?;
            Err::<(), _>(Error::RolledBack)
        })
        .await;
    assert!(outcome.is_err());
    assert_eq!(Item::query().count().on(db).await?, 3);
    guide_insert_select(db).await
}

/// docs/guide/querying.md, "Insert from a select".
async fn guide_insert_select(db: &Db) -> Result<()> {
    // Copy every draft with stock into `items`, in one statement.
    let copied = Item::insert_select(
        (Item::name, Item::qty),
        Draft::filter(Draft::qty.gt(0)).select((Draft::name, Draft::qty)),
    )
    .run()
    .on(db)
    .await?;
    assert_eq!(copied, 3);
    Ok(())
}

async fn json_contains_checks(db: &Db) -> Result<()> {
    for (label, body) in [
        ("a", json!({"kind": "tea", "tags": ["hot", "green"]})),
        ("b", json!({"kind": "coffee", "tags": ["hot"]})),
        ("c", json!({"kind": "tea", "tags": []})),
    ] {
        DocRow::new()
            .set(DocRow::label, label)
            .set(DocRow::body, Json(body))
            .create()
            .on(db)
            .await?;
    }
    let labels = |q: Query<DocRow>| async move {
        q.order(DocRow::id).select(DocRow::label).all().on(db).await
    };
    // Every key and value of the fragment, recursively; an array holds its elements.
    let teas = labels(DocRow::filter(
        DocRow::body.contains(Json(json!({"kind": "tea"}))),
    ))
    .await?;
    assert_eq!(teas, ["a", "c"]);
    let hot = labels(DocRow::filter(
        DocRow::body.contains(Json(json!({"tags": ["hot"]}))),
    ))
    .await?;
    assert_eq!(hot, ["a", "b"]);
    let none = labels(DocRow::filter(
        DocRow::body.contains(Json(json!({"kind": "tea", "tags": ["cold"]}))),
    ))
    .await?;
    assert!(none.is_empty());
    guide_json_contains(db).await
}

/// docs/guide/querying.md, "JSON containment" (the guide's `Product` is `DocRow` here).
async fn guide_json_contains(db: &Db) -> Result<()> {
    // Documents that say they are tea and carry the "green" tag.
    let fair =
        DocRow::filter(DocRow::body.contains(Json(json!({"kind": "tea", "tags": ["green"]}))))
            .select(DocRow::label)
            .all()
            .on(db)
            .await?;
    assert_eq!(fair, ["a"]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    insert_select_checks(&db).await?;
    // jsonb containment does not exist on SQLite: the error names it, nothing is sent.
    let err = DocRow::filter(DocRow::body.contains(Json(json!({"a": 1}))))
        .count()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Unsupported { .. }), "{err}");
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("a4_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    insert_select_checks(&db).await?;
    json_contains_checks(&db).await?;
    for statement in [
        "DROP TABLE a4_drafts",
        "DROP TABLE a4_items",
        "DROP TABLE a4_docs",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
