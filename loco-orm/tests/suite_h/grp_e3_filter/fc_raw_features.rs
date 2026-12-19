//! Unit FC (D198): a raw row that is a model followed by extra columns (`raw::WithValues`, Rails'
//! virtual attributes from `find_by_sql`). SQLite always, Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §100 is `guide_with_values`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw::{self, WithValues};

#[model(table_name = "fcr_firms")]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE fcr_firms (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE fcr_accounts (id INTEGER PRIMARY KEY AUTOINCREMENT, firm_id INTEGER NOT NULL, credit_limit INTEGER)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS fcr_accounts",
    "DROP TABLE IF EXISTS fcr_firms",
    "CREATE TABLE fcr_firms (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE fcr_accounts (id bigserial PRIMARY KEY, firm_id bigint NOT NULL, credit_limit integer)",
];

async fn guide_with_values(db: &Db, numbered: bool) -> Result<()> {
    let ph = |n: usize| {
        if numbered {
            format!("${n}")
        } else {
            "?".to_owned()
        }
    };
    let firm = Firm::new()
        .set(Firm::name, "RailsCore")
        .create()
        .on(db)
        .await?;
    for limit in [50_i32, 55] {
        raw::execute(&format!(
            "INSERT INTO fcr_accounts (firm_id, credit_limit) VALUES ({}, {})",
            ph(1),
            ph(2)
        ))
        .bind(firm.id)
        .bind(limit)
        .run()
        .on(db)
        .await?;
    }

    // `Firm.find_by_sql(..).first.avg`: the model's columns, then the aggregate.
    let sql = format!(
        "SELECT fcr_firms.*, CAST(AVG(fcr_accounts.credit_limit) AS DOUBLE PRECISION) AS avg \
         FROM fcr_firms INNER JOIN fcr_accounts ON fcr_firms.id = fcr_accounts.firm_id \
         WHERE fcr_firms.id = {} GROUP BY fcr_firms.id",
        ph(1)
    );
    let row = raw::query::<WithValues<Firm, (f64,)>>(&sql)
        .bind(firm.id)
        .one()
        .on(db)
        .await?;
    assert_eq!(row.model, firm);
    assert_eq!(row.values.0, 52.5);

    // Two extra columns, one of them NULL.
    let sql = format!(
        "SELECT fcr_firms.*, 7, NULL FROM fcr_firms WHERE fcr_firms.id = {}",
        ph(1)
    );
    let row = raw::query::<WithValues<Firm, (i64, Option<String>)>>(&sql)
        .bind(firm.id)
        .one()
        .on(db)
        .await?;
    assert_eq!(row.model, firm);
    assert_eq!(row.values, (7, None));
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for ddl in SQLITE_DDL {
        raw::execute(ddl).run().on(&db).await?;
    }
    guide_with_values(&db, false).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("fc_raw_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for ddl in POSTGRES_DDL {
        raw::execute(ddl).run().on(&db).await?;
    }
    guide_with_values(&db, true).await?;
    raw::execute("DROP TABLE fcr_accounts")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE fcr_firms").run().on(&db).await?;
    Ok(())
}
