//! D1117, superseded by D1838: `insert_all` with rows that set different columns is refused
//! as in `ActiveRecord`'s `insert_all` ("All objects being inserted must have the same keys");
//! rows that name the same columns take the database `DEFAULT` for what they omit.
//! SQLite always, Postgres when `ORM_PG_URL` is set. Guide §453.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "sx_defaults")]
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
        raw::execute(statement).run().on(db).await?;
    }
    // Rails `insert_all` raises "All objects being inserted must have the same keys"
    // (insert_all.rb:206-210); nothing is sent.
    let mixed = Defaulted::insert_all([
        Defaulted::new().set(Defaulted::code, "a"),
        Defaulted::new()
            .set(Defaulted::code, "b")
            .set(Defaulted::note, "set"),
    ])
    .run()
    .on(db)
    .await;
    match mixed {
        Err(Error::Configuration(message)) => {
            assert_eq!(
                message,
                "All objects being inserted must have the same keys"
            );
        }
        other => panic!("expected the same-keys refusal, got {other:?}"),
    }
    assert_eq!(Defaulted::query().count().on(db).await?, 0);
    // Rows that name the same columns insert; an omitted column is the database DEFAULT for
    // every row, `None` is NULL.
    db.transaction(async |tx| {
        let rows = Defaulted::insert_all([
            Defaulted::new().set(Defaulted::code, "a"),
            Defaulted::new().set(Defaulted::code, "b"),
        ])
        .returning()
        .on(tx)
        .await?;
        let seen: Vec<_> = rows
            .iter()
            .map(|r| (r.code.as_str(), r.note.as_deref(), r.tier))
            .collect();
        assert_eq!(
            seen,
            [("a", Some("dflt"), Some(7)), ("b", Some("dflt"), Some(7))]
        );
        let rows = Defaulted::insert_all([
            Defaulted::new()
                .set(Defaulted::code, "c")
                .set(Defaulted::note, None::<String>),
            Defaulted::new()
                .set(Defaulted::code, "d")
                .set(Defaulted::note, "set"),
        ])
        .returning()
        .on(tx)
        .await?;
        let seen: Vec<_> = rows
            .iter()
            .map(|r| (r.code.as_str(), r.note.as_deref()))
            .collect();
        assert_eq!(seen, [("c", None), ("d", Some("set"))]);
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
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("sx_insert_many_default: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE sx_defaults").run().on(&db).await?;
    Ok(())
}
