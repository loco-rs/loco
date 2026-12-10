//! D1117: `insert_many` with rows that set different columns. A column a row leaves unset
//! takes the database `DEFAULT` for that row; a column a row sets to `None` is NULL. Rows are
//! never required to carry the same keys (ActiveRecord's `insert_all` raises on that).
//! SQLite always, Postgres when `ORM_PG_URL` is set. Guide §453.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "sx_defaults")]
pub struct Defaulted {
    pub id: Id<Defaulted, i32>,
    pub code: String,
    pub note: Option<String>,
    pub tier: Option<i32>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE sx_defaults (id INTEGER PRIMARY KEY AUTOINCREMENT, code TEXT NOT NULL, \
     note TEXT DEFAULT 'dflt', tier INTEGER DEFAULT 7)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS sx_defaults",
    "CREATE TABLE sx_defaults (id serial PRIMARY KEY, code text NOT NULL, \
     note text DEFAULT 'dflt', tier integer DEFAULT 7)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    db.transaction(async |tx| {
        let rows = Defaulted::insert_many([
            Defaulted::new().code("a"),
            Defaulted::new().code("b").note("set"),
            Defaulted::new().code("c").tier(1),
            Defaulted::new().code("d").note(None::<String>).tier(2),
            Defaulted::new().code("e"),
        ])
        .returning(tx)
        .await?;
        let seen: Vec<_> = rows
            .iter()
            .map(|r| (r.code.as_str(), r.note.as_deref(), r.tier))
            .collect();
        assert_eq!(
            seen,
            [
                ("a", Some("dflt"), Some(7)),
                ("b", Some("set"), Some(7)),
                ("c", Some("dflt"), Some(1)),
                ("d", None, Some(2)),
                ("e", Some("dflt"), Some(7)),
            ]
        );
        Ok(())
    })
    .await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("sx_insert_many_default: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE sx_defaults").run(&db).await?;
    Ok(())
}
