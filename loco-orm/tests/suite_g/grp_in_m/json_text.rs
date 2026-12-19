//! `loco_orm::sql::json_text` (D945): the text of one key of a JSON document, compared in SQL;
//! `->>` on PostgreSQL, `json_extract` on SQLite. SQLite always; Postgres when `ORM_PG_URL` is
//! set. `docs/guide/querying.md` "Read a JSON key" is `guide_json_text`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::{count, json_text};

#[model(table_name = "jt_events")]
pub struct Ev {
    pub id: Id<Ev>,
    pub props: Option<Json<serde_json::Value>>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE jt_events (id INTEGER PRIMARY KEY AUTOINCREMENT, props TEXT)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS jt_events",
    "CREATE TABLE jt_events (id bigserial PRIMARY KEY, props jsonb)",
];

/// `Ev.where("properties->>'plan' = ?", "pro").count`, typed.
async fn guide_json_text(db: &Db, key: &str, value: &str) -> Result<i64> {
    let n: i64 = Ev::filter(json_text(Ev::props, key).eq(value))
        .count()
        .on(db)
        .await?;
    Ok(n)
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for doc in [
        r#"{"plan":"pro","a.b":"x"}"#,
        r#"{"plan":"pro"}"#,
        r#"{"plan":"free","a.b":"y"}"#,
        r#"{"plan":null,"a.b":"x"}"#,
        r#"{"other":1}"#,
    ] {
        raw::execute(&format!("INSERT INTO jt_events (props) VALUES ('{doc}')"))
            .run()
            .on(db)
            .await?;
    }
    raw::execute("INSERT INTO jt_events (props) VALUES (NULL)")
        .run()
        .on(db)
        .await?;
    assert_eq!(guide_json_text(db, "plan", "pro").await?, 2);
    assert_eq!(guide_json_text(db, "plan", "free").await?, 1);
    // A dotted key is one key, not a path.
    assert_eq!(guide_json_text(db, "a.b", "x").await?, 2);
    assert_eq!(guide_json_text(db, "missing", "x").await?, 0);
    // Selected back as text; absent key, JSON null and SQL NULL are all NULL.
    let got: Vec<Option<String>> = Ev::query()
        .select(json_text(Ev::props, "plan"))
        .order(Ev::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        got,
        vec![
            Some("pro".to_string()),
            Some("pro".to_string()),
            Some("free".to_string()),
            None,
            None,
            None
        ]
    );
    let n: Vec<i64> = Ev::query()
        .filter(json_text(Ev::props, "plan").eq("pro"))
        .select(count())
        .all()
        .on(db)
        .await?;
    assert_eq!(n, vec![2]);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await?;
    // A quote cannot be written into a SQLite JSON path.
    let err = guide_json_text(&db, "a\"b", "x").await.unwrap_err();
    assert!(matches!(err, Error::Configuration(_)), "{err:?}");
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("json_text: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE jt_events").run().on(&db).await?;
    Ok(())
}
