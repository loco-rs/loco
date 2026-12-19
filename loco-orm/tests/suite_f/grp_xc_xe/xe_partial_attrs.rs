//! A record read with a column subset, as Rails (unit XE, D1915): the key column is always an attribute (nil when `select`
//! left it out: `Topic.select(:title).first.id` is nil, `attribute_names` ends with `"id"`), `read_attribute` and
//! `attribute_present?` of a missing column answer nil / false instead of raising, the typed reader and `[]` raise
//! `MissingAttributeError` with Rails' message `missing attribute 'age' for Account`. Corpus `attrassign.09`-`11` diff it
//! against `ActiveRecord`. SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xe_pa_accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
    pub age: Option<i32>,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE xe_pa_accounts (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, age INTEGER)",
];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS xe_pa_accounts",
    "CREATE TABLE xe_pa_accounts (id bigserial PRIMARY KEY, name text NOT NULL, age integer)",
];

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Account::new()
        .set(Account::name, "Ada")
        .set(Account::age, Some(36))
        .create()
        .on(db)
        .await?;
    let p = Account::query()
        .select_partial(Account::name)
        .first()
        .on(db)
        .await?
        .unwrap();
    // The key is an attribute, nil.
    assert_eq!(p.attribute_names(), ["name", "id"]);
    assert!(p.has(Account::id));
    assert_eq!(p.read(Account::id), None);
    // A selected key stays where it was selected.
    let p2 = Account::query()
        .select_partial((Account::id, Account::name))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(p2.attribute_names(), ["id", "name"]);
    assert_eq!(p2.read(Account::id).map(Id::into_inner), Some(1));
    // `read_attribute` / `attribute_present?` of a column that was not selected.
    assert_eq!(p.read(Account::age), None);
    assert!(!p.present(Account::age));
    assert!(p.present(Account::name));
    // The typed reader raises, with Rails' message.
    let err = p.get(Account::age).unwrap_err();
    assert!(matches!(err, Error::MissingAttribute { .. }));
    assert_eq!(err.to_string(), "missing attribute 'age' for Account");
    Ok(())
}

#[tokio::test]
async fn partial_attributes() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &SQLITE_DDL).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xe_partial_attrs: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE xe_pa_accounts")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
