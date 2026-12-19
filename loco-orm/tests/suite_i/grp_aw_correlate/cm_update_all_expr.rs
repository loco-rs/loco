//! CM (D904): `update_all` with a column expression (`hits = hits + 1`) on a model with a
//! `#[lock_version]`. The typed form moves the version once, as Rails' hash form does; `keep_version()` keeps it where it is, which is what
//! Rails' string form (`update_all("hits = hits + 1")`) leaves. Behaviour on SQLite always and
//! on Postgres when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::missing_const_for_fn
)]

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

// guide: update_all with a column expression
#[model(table_name = "cm_counters")]
pub struct Counter {
    pub id: Id<Counter>,
    pub name: String,
    pub hits: i32,
    #[lock_version]
    pub revision: i32,
}

const SQLITE_DDL: &str = "CREATE TABLE cm_counters (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     name TEXT NOT NULL, hits INTEGER NOT NULL, revision INTEGER NOT NULL DEFAULT 0)";
const POSTGRES_DDL: &str = "CREATE TABLE cm_counters (id bigserial PRIMARY KEY, \
     name text NOT NULL, hits integer NOT NULL, revision integer NOT NULL DEFAULT 0)";

async fn checks(db: &Db, ddl: &str) -> Result<()> {
    raw::execute(ddl).run().on(db).await?;
    let a = Counter::new()
        .set(Counter::name, "a")
        .set(Counter::hits, 1)
        .create()
        .on(db)
        .await?;
    Counter::new()
        .set(Counter::name, "b")
        .set(Counter::hits, 10)
        .create()
        .on(db)
        .await?;

    // `hits = hits + 1` on one row: the version moves up by one.
    let n = Counter::filter(Counter::name.eq("a"))
        .change()
        .set(Counter::hits, Counter::hits + 1)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(n, 1);
    let row = Counter::find(a.id).on(db).await?;
    assert_eq!((row.hits, row.revision), (2, 1));

    // A copy loaded before the bulk write is stale.
    let stale = a.change().set(Counter::name, "z").update().on(db).await;
    assert!(matches!(stale, Err(Error::Stale { .. })), "{stale:?}");

    // The lock column named in the SET: the bulk write leaves the version alone.
    let n = Counter::filter(Counter::name.eq("b"))
        .change()
        .set(Counter::hits, Counter::hits + 5)
        .keep_version()
        .update_all()
        .on(db)
        .await?;
    assert_eq!(n, 1);
    let b = Counter::filter(Counter::name.eq("b")).sole().on(db).await?;
    assert_eq!((b.hits, b.revision), (15, 0));

    raw::execute("DROP TABLE cm_counters").run().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn update_all_with_column_expression_on_both_dialects() -> Result<()> {
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:")).await?;
    checks(&db, SQLITE_DDL).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("cm_update_all_expr: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect_with(ConnectOptions::new(url)).await?;
    checks(&db, POSTGRES_DDL).await
}
