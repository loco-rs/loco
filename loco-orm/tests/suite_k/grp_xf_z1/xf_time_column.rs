//! A `time` column on SQLite is spelled the way Rails writes it, `2000-01-01 HH:MM:SS.ffffff`
//! (`ActiveModel::Type::Time` serialises onto 2000-01-01), so rows written by Rails and rows written here
//! sort and compare together, and a bare `HH:MM:SS` written by hand still reads (XF, D1844; corpus timekeeper TK08).
//! SQLite always; Postgres when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xf_times")]
pub struct Slot {
    pub id: Id<Slot>,
    pub name: String,
    pub at: Option<Time>,
}

#[model(table_name = "xf_times")]
pub struct Stored {
    pub id: Id<Stored>,
    pub at: Option<String>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE xf_times (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, at TEXT)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS xf_times",
    "CREATE TABLE xf_times (id bigserial PRIMARY KEY, name text NOT NULL, at time(6))",
];

fn t(s: &str) -> Time {
    s.parse().unwrap()
}

async fn names(db: &Db, q: Query<Slot, Slot>) -> Vec<String> {
    q.order((Slot::at.asc(), Slot::id.asc()))
        .all()
        .on(db)
        .await
        .unwrap()
        .into_iter()
        .map(|s| s.name)
        .collect()
}

async fn every_check(db: &Db, ddl: &[&str], sqlite: bool) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for (n, at) in [
        ("late", "23:59:59"),
        ("midnight", "00:00:00"),
        ("noon", "12:30:45"),
        ("early", "08:00:00"),
    ] {
        Slot::new()
            .set(Slot::name, n)
            .set(Slot::at, Some(t(at)))
            .create()
            .on(db)
            .await?;
    }
    // Round trip and order: the same on both dialects.
    let rows = Slot::query().order(Slot::id).all().on(db).await?;
    assert_eq!(
        rows.iter()
            .map(|s| s.at.unwrap().to_string())
            .collect::<Vec<_>>(),
        ["23:59:59", "00:00:00", "12:30:45", "08:00:00"]
    );
    assert_eq!(
        names(db, Slot::query()).await,
        ["midnight", "early", "noon", "late"]
    );
    assert_eq!(
        names(
            db,
            Slot::filter(Slot::at.between(t("08:00:00"), t("12:00:00")))
        )
        .await,
        ["early"]
    );
    if sqlite {
        // The stored text is Rails' spelling: the fraction only when the microseconds are not zero (recorded traces).
        let stored = Stored::query().order(Stored::id).all().on(db).await?;
        assert_eq!(stored[0].at.as_deref(), Some("2000-01-01 23:59:59"));
        // A row Rails wrote, and a bare time written by hand, read and sort with ours.
        raw::execute(
            "INSERT INTO xf_times (name, at) VALUES ('rails', '2000-01-01 09:15:00.500000')",
        )
        .run()
        .on(db)
        .await?;
        raw::execute("INSERT INTO xf_times (name, at) VALUES ('bare', '10:00:00')")
            .run()
            .on(db)
            .await?;
        let rails = Slot::filter(Slot::name.eq("rails"))
            .first()
            .on(db)
            .await?
            .unwrap();
        assert_eq!(rails.at.unwrap(), t("09:15:00.5"));
        let bare = Slot::filter(Slot::name.eq("bare"))
            .first()
            .on(db)
            .await?
            .unwrap();
        assert_eq!(bare.at.unwrap(), t("10:00:00"));
        // A comparison against Rails-written text: 08:00 <= 09:15:00.5 < 10:00 only for the Rails-spelled rows.
        let morning = names(
            db,
            Slot::filter(Slot::at.between(t("08:00:00"), t("09:30:00"))),
        )
        .await;
        assert_eq!(morning, ["early", "rails"]);
    }
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL, true).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL, false).await
}
