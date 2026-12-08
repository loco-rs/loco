//! `dependent = restrict_with_error` (unit AG, D392): a `destroy` of a parent that still has
//! children answers `Err(Error::Validation)` carrying Rails' base message, and changes nothing.
//! Runs against SQLite always and Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §147 is `guide_restrict_with_error`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "ag_firms")]
#[has_many(clients: Client, dependent = restrict_with_error)]
#[has_one(account: Account, dependent = restrict_with_error)]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: String,
}

#[model(table = "ag_clients")]
#[belongs_to(firm: Firm)]
pub struct Client {
    pub id: Id<Client>,
    pub firm_id: Id<Firm>,
}

#[model(table = "ag_accounts")]
#[belongs_to(firm: Firm)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Id<Firm>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE ag_firms (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE ag_clients (id INTEGER PRIMARY KEY AUTOINCREMENT, firm_id INTEGER NOT NULL)",
    "CREATE TABLE ag_accounts (id INTEGER PRIMARY KEY AUTOINCREMENT, firm_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS ag_clients",
    "DROP TABLE IF EXISTS ag_accounts",
    "DROP TABLE IF EXISTS ag_firms",
    "CREATE TABLE ag_firms (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE ag_clients (id bigserial PRIMARY KEY, firm_id bigint NOT NULL)",
    "CREATE TABLE ag_accounts (id bigserial PRIMARY KEY, firm_id bigint NOT NULL)",
];

/// `firm.destroy` with a client: false, `errors.full_messages` is Rails' text, the firm stays.
async fn guide_restrict_with_error(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let firm = Firm::new().name("Acme").create(db).await?;
    // No dependents: the destroy goes through.
    Firm::new()
        .name("Empty")
        .create(db)
        .await?
        .delete(db)
        .await?;

    Client::new().firm_id(firm.id).create(db).await?;
    let err = firm.clone().delete(db).await.unwrap_err();
    let errors = err.validation().expect("a validation error");
    assert_eq!(
        errors.full_messages(),
        ["Cannot delete record because dependent clients exist"]
    );
    assert_eq!(Firm::query().count(db).await?, 1);
    assert_eq!(Client::query().count(db).await?, 1);

    // has_one: the singular wording.
    Client::filter(Client::firm_id.eq(firm.id))
        .delete_all(db)
        .await?;
    Account::new().firm_id(firm.id).create(db).await?;
    let err = firm.clone().delete(db).await.unwrap_err();
    assert_eq!(
        err.validation()
            .expect("a validation error")
            .full_messages(),
        ["Cannot delete record because a dependent account exists"]
    );
    Account::filter(Account::firm_id.eq(firm.id))
        .delete_all(db)
        .await?;
    firm.delete(db).await?;
    assert_eq!(Firm::query().count(db).await?, 0);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    guide_restrict_with_error(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ag_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    guide_restrict_with_error(&db, &POSTGRES_DDL).await
}
