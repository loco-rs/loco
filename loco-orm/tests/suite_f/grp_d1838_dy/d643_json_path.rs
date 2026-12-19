//! D643: typed JSON path reads (`number_at`, `text_at`) on `Json<T>` columns. SQLite
//! `json_extract`, PostgreSQL `jsonb_extract_path`. The same checks run on SQLite always and
//! on PostgreSQL when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::expr::{JsonDoc, JsonPath};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use loco_orm::Json;
use serde_json::{json, Value as Doc};

#[model(table_name = "d643_jobs")]
pub struct Job {
    pub id: Id<Job>,
    pub label: String,
    pub args: Json<Doc>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE d643_jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL, args TEXT NOT NULL)"];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS d643_jobs",
    "CREATE TABLE d643_jobs (id bigserial PRIMARY KEY, label text NOT NULL, args jsonb NOT NULL)",
];

#[test]
fn snapshots() {
    let q = Job::filter(Job::args.number_at(&["tenant", "id"]).eq(42.0));
    assert_eq!(
        q.to_sql(Dialect::Sqlite).unwrap(),
        r#"SELECT "d643_jobs"."id", "d643_jobs"."label", "d643_jobs"."args" FROM "d643_jobs" WHERE CASE WHEN json_type("d643_jobs"."args", '$."tenant"."id"') IN ('integer', 'real') THEN json_extract("d643_jobs"."args", '$."tenant"."id"') END = ?"#
    );
    let sql = q.to_sql(Dialect::Postgres).unwrap();
    assert!(
        sql.contains(
            "jsonb_typeof(jsonb_extract_path(CAST(\"d643_jobs\".\"args\" AS jsonb), 'tenant', 'id')) = 'number'"
        ),
        "{sql}"
    );
    assert!(sql.contains("::float8 END = $1"), "{sql}");
}

async fn seed_rows(db: &Db) -> Result<()> {
    for (label, args) in [
        ("int", json!({"tenant_id": 42, "name": "a"})),
        ("float", json!({"tenant_id": 42.0, "name": "b"})),
        ("string", json!({"tenant_id": "42", "name": "c"})),
        ("other", json!({"tenant_id": 7, "name": "42"})),
        ("missing", json!({"name": "d"})),
        ("null", json!({"tenant_id": null})),
        ("nested", json!({"a": {"b": {"c": 42}}})),
    ] {
        Job::new()
            .set(Job::label, label)
            .set(Job::args, Json(args))
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

async fn checks(db: &Db) -> Result<()> {
    seed_rows(db).await?;
    let labels =
        |q: Query<Job>| async move { q.order(Job::id).select(Job::label).all().on(db).await };
    // A JSON number 42 or 42.0; the string "42" is not one.
    let n = labels(Job::filter(Job::args.number_at(&["tenant_id"]).eq(42.0))).await?;
    assert_eq!(n, ["int", "float"]);
    // Text reads only strings.
    let s = labels(Job::filter(Job::args.text_at(&["tenant_id"]).eq("42"))).await?;
    assert_eq!(s, ["string"]);
    let name = labels(Job::filter(Job::args.text_at(&["name"]).eq("42"))).await?;
    assert_eq!(name, ["other"]);
    // A nested path; a missing key or a JSON null reads as SQL NULL.
    let deep = labels(Job::filter(Job::args.number_at(&["a", "b", "c"]).eq(42.0))).await?;
    assert_eq!(deep, ["nested"]);
    let absent = labels(Job::filter(Job::args.number_at(&["tenant_id"]).is_null())).await?;
    assert_eq!(absent, ["string", "missing", "null", "nested"]);
    let range = labels(Job::filter(Job::args.number_at(&["tenant_id"]).lt(10.0))).await?;
    assert_eq!(range, ["other"]);
    Ok(())
}

/// Text that only a `json` column keeps (key order, whitespace, a duplicate key, `1e2`), read
/// through the `jsonb` cast. The native `json_*` functions return the object as written; `jsonb`
/// returns it normalized. The typed reads extract scalars only, so they give the same answer
/// either way.
async fn json_text_through_jsonb(db: &Db) -> Result<()> {
    let doc = r#"{"tenant_id": 1e2, "name": {"z": 1,  "b": 2, "b": 3}, "k": "x", "k": "y"}"#;
    raw::execute(&format!(
        "INSERT INTO d643_jobs (label, args) VALUES ('raw', '{doc}')"
    ))
    .run()
    .on(db)
    .await?;
    let (native, cast) = raw::query::<(String, String)>(
        "SELECT json_extract_path_text(args, 'name'), \
         jsonb_extract_path_text(CAST(args AS jsonb), 'name') FROM d643_jobs WHERE label = 'raw'",
    )
    .one()
    .on(db)
    .await?;
    assert_eq!(native, r#"{"z": 1,  "b": 2, "b": 3}"#);
    assert_eq!(cast, r#"{"b": 3, "z": 1}"#);
    let (native, cast) = raw::query::<(String, String)>(
        "SELECT json_extract_path_text(args, 'tenant_id'), \
         jsonb_extract_path_text(CAST(args AS jsonb), 'tenant_id') FROM d643_jobs \
         WHERE label = 'raw'",
    )
    .one()
    .on(db)
    .await?;
    assert_eq!((native.as_str(), cast.as_str()), ("1e2", "100"));

    let raw_row = |c: Cond<Job>| async move {
        Job::filter(Job::label.eq("raw") & c)
            .select(Job::label)
            .all()
            .on(db)
            .await
    };
    // 1e2 reads as the number 100; the last of the duplicate keys wins, as `json_*` does.
    assert_eq!(
        raw_row(Job::args.number_at(&["tenant_id"]).eq(100.0)).await?,
        ["raw"]
    );
    assert_eq!(raw_row(Job::args.text_at(&["k"]).eq("y")).await?, ["raw"]);
    // An object is not text: `text_at` reads NULL rather than the normalized object.
    assert_eq!(
        raw_row(Job::args.text_at(&["name"]).is_null()).await?,
        ["raw"]
    );
    raw::execute("DELETE FROM d643_jobs WHERE label = 'raw'")
        .run()
        .on(db)
        .await?;
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for ddl in SQLITE_DDL {
        raw::execute(ddl).run().on(&db).await?;
    }
    checks(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d643_json_path: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for ddl in POSTGRES_DDL {
        raw::execute(ddl).run().on(&db).await?;
    }
    checks(&db).await?;
    // A `json` (not `jsonb`) column, which `t.json` creates: the path reads cast the document to
    // `jsonb`, so they are not a missing-function error (42883). `@>` is left as written, as in
    // Rails: `json` has no containment operator.
    raw::execute("DROP TABLE d643_jobs").run().on(&db).await?;
    raw::execute(&POSTGRES_DDL[1].replace("jsonb", "json"))
        .run()
        .on(&db)
        .await?;
    checks(&db).await?;
    let held = Job::filter(Job::args.contains(Json(json!({"name": "42"}))));
    assert!(held.select(Job::label).all().on(&db).await.is_err());
    json_text_through_jsonb(&db).await?;
    raw::execute("DROP TABLE d643_jobs").run().on(&db).await?;
    Ok(())
}
