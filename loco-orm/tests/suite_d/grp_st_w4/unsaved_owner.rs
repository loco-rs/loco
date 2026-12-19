//! Unsaved owners (Rails `Firm.new.clients`, D949): a draft owner holds its collection in the
//! graph and reads nothing; a draft that holds its key reads by that key; a blank key reads
//! nothing and sends no statement. SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::write::Graph;

#[model(table_name = "uo_firms")]
#[has_many(clients: Client, foreign_key = firm_id)]
#[has_many(essays: Essay, foreign_key = writer_name, primary_key = name)]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: Option<String>,
}

#[model(table_name = "uo_clients")]
#[belongs_to(firm: Firm, foreign_key = firm_id)]
pub struct Client {
    pub id: Id<Client>,
    pub firm_id: Option<Id<Firm>>,
    pub label: Option<String>,
}

#[model(table_name = "uo_essays")]
pub struct Essay {
    pub id: Id<Essay>,
    pub writer_name: Option<String>,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE uo_firms (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
    "CREATE TABLE uo_clients (id INTEGER PRIMARY KEY AUTOINCREMENT, firm_id INTEGER, label TEXT)",
    "CREATE TABLE uo_essays (id INTEGER PRIMARY KEY AUTOINCREMENT, writer_name TEXT)",
];
const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS uo_essays",
    "DROP TABLE IF EXISTS uo_clients",
    "DROP TABLE IF EXISTS uo_firms",
    "CREATE TABLE uo_firms (id bigserial PRIMARY KEY, name text)",
    "CREATE TABLE uo_clients (id bigserial PRIMARY KEY, firm_id bigint, label text)",
    "CREATE TABLE uo_essays (id bigserial PRIMARY KEY, writer_name text)",
];

/// The statements `run` sends.
async fn statements<F, Fut, T>(db: &Db, run: F) -> (T, Vec<String>)
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = T>,
{
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    let out = run().await;
    db.on_statement(|_| {});
    let sql = seen.lock().unwrap().clone();
    (out, sql)
}

async fn every_check(db: &Db) -> Result<()> {
    Essay::new()
        .set(Essay::writer_name, "David")
        .create()
        .on(db)
        .await?;
    Essay::new()
        .set(Essay::writer_name, "Mary")
        .create()
        .on(db)
        .await?;
    let stored = Client::new()
        .set(Client::label, "Persisted")
        .create()
        .on(db)
        .await?;

    // `test_push_does_not_lose_additions_to_new_record` / `test_append_behaves_like_push`:
    // the new owner's collection holds what was pushed, with no statement.
    let (graph, sql) = statements(db, || async {
        Graph::create(Firm::new().set(Firm::name, "Josh"))
            .has_many(Firm::clients, Client::new().set(Client::label, "a"))
    })
    .await;
    assert_eq!(graph.attached(Firm::clients), 1);
    assert!(sql.is_empty(), "{sql:?}");

    // `test_transactions_when_adding_to_new_record`, `..._replacing_on_new_record`:
    // `concat` and `=` on a new owner write nothing.
    let (replaced, sql) = statements(db, || async {
        Graph::create(Firm::new())
            .has_many(Firm::clients, Client::new().set(Client::label, "x"))
            .has_many(Firm::clients, Client::new().set(Client::label, "y"))
    })
    .await;
    assert_eq!(replaced.attached(Firm::clients), 2);
    assert!(sql.is_empty(), "{sql:?}");

    // `test_transaction_when_deleting_new_record`: add a built record then destroy it.
    let (after, sql) = statements(db, || async {
        Graph::create(Firm::new())
            .has_many(
                Firm::clients,
                Client::new().set(Client::label, "New Client"),
            )
            .detach(
                Firm::clients,
                Client::new().set(Client::label, "New Client"),
            )
    })
    .await;
    assert_eq!(after.attached(Firm::clients), 0);
    assert!(sql.is_empty(), "{sql:?}");

    // `test_included_in_collection_for_new_records`: a stored client is not in a new firm's
    // collection until it is attached.
    let (held, sql) = statements(db, || async {
        let bare = Graph::create(Firm::new());
        let with = Graph::create(Firm::new()).has_many(Firm::clients, Graph::of(&stored));
        (
            bare.includes(Firm::clients, &stored),
            with.includes(Firm::clients, &stored),
        )
    })
    .await;
    assert_eq!(held, (false, true));
    assert!(sql.is_empty(), "{sql:?}");

    // `test_custom_primary_key_on_new_record_should_fetch_with_query`: a draft that holds the
    // key the relation links by reads with one statement.
    let (n, sql) = statements(db, || async {
        Firm::new()
            .set(Firm::name, "David")
            .related(Firm::essays)
            .count()
            .on(db)
            .await
    })
    .await;
    assert_eq!(n?, 1);
    assert_eq!(sql.len(), 1, "{sql:?}");

    // `test_blank_custom_primary_key_on_new_record_should_not_run_queries`.
    let (n, sql) = statements(db, || async {
        Firm::new().related(Firm::essays).count().on(db).await
    })
    .await;
    assert_eq!(n?, 0);
    assert!(sql.is_empty(), "{sql:?}");

    // `test_belongs_to_with_new_object`: a new client has no firm.
    let (firm, sql) = statements(db, || async {
        Client::new().related(Client::firm).first().on(db).await
    })
    .await;
    assert!(firm?.is_none());
    assert!(sql.is_empty(), "{sql:?}");
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for s in SQLITE_DDL {
        raw::execute(s).run().on(&db).await?;
    }
    every_check(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("unsaved_owner: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for s in POSTGRES_DDL {
        raw::execute(s).run().on(&db).await?;
    }
    every_check(&db).await
}
