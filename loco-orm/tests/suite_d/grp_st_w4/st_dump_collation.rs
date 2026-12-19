//! The schema dump writes a column's collation (D1013, SX's D659 gap): `.collation(..)` for a
//! non-default one, nothing for a default one. SQLite always, PostgreSQL with `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::migrate::DumpOptions;
use loco_orm::prelude::*;
use loco_orm::raw;

async fn dump(db: &Db, ddl: &[&str]) -> Result<String> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let only = DumpOptions::new().only(&["st_collated"]);
    Ok(db.dump_schema(&only).await?.render())
}

#[tokio::test]
async fn sqlite_dump_names_a_collation() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    let text = dump(
        &db,
        &[
            "CREATE TABLE st_collated (id INTEGER PRIMARY KEY AUTOINCREMENT, \
           name VARCHAR(40) COLLATE NOCASE NOT NULL, code TEXT COLLATE BINARY, plain TEXT)",
        ],
    )
    .await?;
    assert!(
        text.contains(r#"t.string("name").limit(40).collation(Collation::NoCase);"#),
        "{text}"
    );
    assert!(text.contains("Collation::Binary"), "{text}");
    assert_eq!(text.matches(".collation(").count(), 2, "{text}");
    Ok(())
}

#[tokio::test]
async fn postgres_dump_names_a_collation() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    let text = dump(
        &db,
        &[
            "DROP TABLE IF EXISTS st_collated",
            "CREATE TABLE st_collated (id bigserial PRIMARY KEY, name text COLLATE \"C\" NOT NULL, \
             plain text NOT NULL)",
        ],
    )
    .await?;
    assert!(
        text.contains(r#"t.text("name").collation(Collation::Binary);"#),
        "{text}"
    );
    assert_eq!(text.matches(".collation(").count(), 1, "{text}");
    Ok(())
}
