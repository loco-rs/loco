//! D1350 (D960): a record that is not stored yet. Reading a relation of a create shape
//! sends one statement when the link's key is set and none when it is not; a `Graph`
//! holds attached records and `set_ids` keys for the save (`attached`, `targets`, `ids`
//! read them back, nothing is sent), and the save links them. SQLite always, Postgres
//! with `ORM_PG_URL`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, Graph};

#[model(table_name = "ag_uo_companies")]
#[has_many(clients: UoClient, foreign_key = company_id)]
#[has_many(contracts: UoContract, foreign_key = company_id)]
pub struct UoCompany {
    pub id: Id<UoCompany>,
    pub name: Option<String>,
}

#[model(table_name = "ag_uo_clients")]
#[belongs_to(company: UoCompany, foreign_key = company_id)]
pub struct UoClient {
    pub id: Id<UoClient>,
    pub company_id: Option<Id<UoCompany>>,
    pub name: Option<String>,
}

#[model(table_name = "ag_uo_contracts")]
#[belongs_to(company: UoCompany, foreign_key = company_id)]
pub struct UoContract {
    pub id: Id<UoContract>,
    pub company_id: Option<Id<UoCompany>>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE ag_uo_companies (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE ag_uo_clients (id INTEGER PRIMARY KEY AUTOINCREMENT, company_id INTEGER, name TEXT)",
    "CREATE TABLE ag_uo_contracts (id INTEGER PRIMARY KEY AUTOINCREMENT, company_id INTEGER)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS ag_uo_clients",
    "DROP TABLE IF EXISTS ag_uo_contracts",
    "DROP TABLE IF EXISTS ag_uo_companies",
    "CREATE TABLE ag_uo_companies (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE ag_uo_clients (id bigserial PRIMARY KEY, company_id bigint, name text)",
    "CREATE TABLE ag_uo_contracts (id bigserial PRIMARY KEY, company_id bigint)",
];

type Count = Arc<Mutex<usize>>;

fn count(db: &Db) -> Count {
    let n: Count = Arc::default();
    let sink = n.clone();
    db.on_statement(move |_| *sink.lock().unwrap() += 1);
    n
}

fn take(n: &Count) -> usize {
    std::mem::take(&mut *n.lock().unwrap())
}

async fn unsaved_owner(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let sent = count(db);
    take(&sent);

    // A shape with no key reads nothing: the null relation.
    let shape = UoCompany::new();
    assert_eq!(
        shape
            .clone()
            .related(UoCompany::clients)
            .count()
            .on(db)
            .await?,
        0
    );
    assert!(shape
        .related(UoCompany::clients)
        .all()
        .on(db)
        .await?
        .is_empty());
    assert!(UoCompany::new()
        .related(UoCompany::contracts)
        .first()
        .on(db)
        .await?
        .is_none());
    assert_eq!(take(&sent), 0, "an unset key sends nothing");

    // A `belongs_to` of a shape whose foreign key is unset is nil, and sends nothing.
    assert!(UoClient::new()
        .related(UoClient::company)
        .first()
        .on(db)
        .await?
        .is_none());
    assert_eq!(take(&sent), 0);

    // Holding records: attach, detach and replace send nothing.
    let graph = Graph::create(UoCompany::new().set(UoCompany::name, "Acme"))
        .has_many(
            UoCompany::clients,
            UoClient::new().set(UoClient::name, "one"),
        )
        .has_many(
            UoCompany::clients,
            UoClient::new().set(UoClient::name, "two"),
        );
    assert_eq!(graph.attached(UoCompany::clients), 2);
    let graph = graph.detach(
        UoCompany::clients,
        UoClient::new().set(UoClient::name, "one"),
    );
    assert_eq!(graph.attached(UoCompany::clients), 1);
    assert_eq!(graph.targets(UoCompany::clients).len(), 1);
    assert_eq!(take(&sent), 0, "an unsaved owner holds records in memory");

    // `ids` answers `[]` before `set_ids`, and the keys given after it, in order.
    assert!(graph.ids(UoCompany::contracts).is_empty());
    let a = UoContract::new().create().on(db).await?;
    let b = UoContract::new().create().on(db).await?;
    let c = UoContract::new().create().on(db).await?;
    take(&sent);
    let graph = Graph::create(UoCompany::new().set(UoCompany::name, "Some Company"))
        .set_ids(UoCompany::contracts, [b.id, a.id]);
    assert_eq!(graph.ids(UoCompany::contracts), vec![b.id, a.id]);
    assert_eq!(
        take(&sent),
        0,
        "contract_ids on an unsaved owner reads nothing"
    );

    // The save links the named contracts to the new company, and only those.
    let company = graph.save().on(db).await?;
    let linked = company
        .related(UoCompany::contracts)
        .order(UoContract::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        linked.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![a.id, b.id]
    );
    assert_eq!(UoContract::find(c.id).on(db).await?.company_id, None);
    assert_eq!(
        UoContract::find(a.id).on(db).await?.company_id,
        Some(company.id)
    );

    // A shape whose key is set reads the database: one statement.
    take(&sent);
    let held = UoContract::new()
        .set(UoContract::company_id, company.id)
        .related(UoContract::company)
        .first()
        .on(db)
        .await?;
    assert_eq!(held.map(|c| c.id), Some(company.id));
    assert_eq!(take(&sent), 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    unsaved_owner(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ag_unsaved_owner: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    unsaved_owner(&db, &POSTGRES_DDL).await
}
