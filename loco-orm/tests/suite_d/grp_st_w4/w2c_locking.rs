//! W2c: a nullable `#[lock_version]` (NULL counts as 0, Rails' lock type), and the
//! record key in `Error::Stale`. Behaviour on SQLite always and on Postgres when
//! `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::missing_const_for_fn
)]

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

// guide: nullable lock
#[model(table_name = "w2c_gadgets")]
pub struct Gadget {
    pub id: Id<Gadget>,
    pub title: String,
    #[lock_version]
    pub revision: Option<i32>,
}

const SQLITE_DDL: &str = "CREATE TABLE w2c_gadgets (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     title TEXT NOT NULL, revision INTEGER)";
const POSTGRES_DDL: &str = "CREATE TABLE w2c_gadgets (id bigserial PRIMARY KEY, \
     title text NOT NULL, revision integer)";

async fn checks(db: &Db, ddl: &str) -> Result<()> {
    raw::execute(ddl).run().on(db).await?;
    // A row written by something that does not know the lock column: NULL.
    raw::execute("INSERT INTO w2c_gadgets (title) VALUES ('first')")
        .run()
        .on(db)
        .await?;
    let id = Gadget::first().on(db).await?.expect("a row").id;
    let one = Gadget::find(id).on(db).await?;
    let other = Gadget::find(id).on(db).await?;
    assert_eq!(one.revision, None);

    let one = one
        .change()
        .set(Gadget::title, "second")
        .update()
        .on(db)
        .await?;
    assert_eq!(one.revision, Some(1));

    // The other copy still holds NULL: stale, and the error names the record.
    let stale = other
        .clone()
        .change()
        .set(Gadget::title, "third")
        .update()
        .on(db)
        .await;
    let Err(Error::Stale { model, key, action }) = stale else {
        panic!("expected a stale error, got {stale:?}");
    };
    assert_eq!(model, "Gadget");
    assert_eq!(action, "update");
    assert!(key.contains(&id.to_string()), "{key}");
    assert!(matches!(
        other.destroy().on(db).await,
        Err(Error::Stale { .. })
    ));

    let again = one
        .change()
        .set(Gadget::title, "fourth")
        .update()
        .on(db)
        .await?;
    assert_eq!(again.revision, Some(2));
    raw::execute("DROP TABLE w2c_gadgets").run().on(db).await?;
    Ok(())
}

#[tokio::test]
async fn nullable_lock_version_on_both_dialects() -> Result<()> {
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:")).await?;
    checks(&db, SQLITE_DDL).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("w2c_locking: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect_with(ConnectOptions::new(url)).await?;
    checks(&db, POSTGRES_DDL).await
}
