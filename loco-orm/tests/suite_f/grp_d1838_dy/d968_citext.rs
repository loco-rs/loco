//! `citext` (D968): case-insensitive text round trip, comparison and a unique index.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::pg::Citext;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "d968_users")]
pub struct User {
    pub id: Id<User>,
    pub email: Citext,
    pub nick: Option<Citext>,
}

#[tokio::test]
async fn citext_features() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("d968_citext: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    if raw::execute("CREATE EXTENSION IF NOT EXISTS citext")
        .run()
        .on(&db)
        .await
        .is_err()
    {
        eprintln!("d968: citext extension unavailable on this server; skipped");
        return Ok(());
    }
    raw::execute("DROP TABLE IF EXISTS d968_users")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE d968_users (id bigserial PRIMARY KEY, email citext NOT NULL UNIQUE, \
         nick citext)",
    )
    .run()
    .on(&db)
    .await?;
    let u = User::new()
        .set(User::email, Citext::new("Ada@Example.com"))
        .set(User::nick, Citext::new("Ada"))
        .create()
        .on(&db)
        .await?;
    // The stored case is kept.
    assert_eq!(User::find(u.id).on(&db).await?.email.0, "Ada@Example.com");
    // Comparison ignores case.
    let found = User::query()
        .filter(User::email.eq(Citext::new("ADA@example.COM")))
        .all()
        .on(&db)
        .await?;
    assert_eq!(found.len(), 1);
    // So does the unique index.
    let dup = User::new()
        .set(User::email, Citext::new("ada@example.com"))
        .create()
        .on(&db)
        .await;
    assert!(dup.is_err(), "case-insensitive duplicate must be refused");
    raw::execute("DROP TABLE d968_users").run().on(&db).await?;
    // Leave the shared database as found: the schema-dump tests expect no extensions.
    raw::execute("DROP EXTENSION IF EXISTS citext")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
