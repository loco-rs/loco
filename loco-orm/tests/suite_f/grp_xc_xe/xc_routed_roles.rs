//! Deferred audit XC (D1853): the Rails multi-database pieces Loco lacked. `Routed::transaction`
//! (`connected_to(role: :reading) { Model.transaction { .. } }`: a transaction on the role's pool whose
//! writes raise `ReadOnlyError`), one write-refusal rule for `RoleDb` and `Routed`, and
//! `DatabaseSelector` (Rails `ActiveRecord::Middleware::DatabaseSelector`: reads go to the replica
//! unless the session wrote less than `delay` ago). SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, Base, ConnectOptions, DatabaseSelector, Registry, Role, Scope, ShardKey};

#[model(table_name = "xc_rr_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
}

const APP: Base = Base("primary");

async fn run(url: &str, ddl: &[&str]) {
    let setup = Db::connect(url).await.unwrap();
    for s in ddl {
        raw::execute(s).run().on(&setup).await.unwrap();
    }
    setup.close().await;
    let db = Db::connect_with(ConnectOptions::new(url).replica_url(url))
        .await
        .unwrap();
    let registry = Registry::new().connect(APP, ShardKey::DEFAULT, db.clone());
    let route = |s: &Scope| registry.route(APP, s).unwrap();
    let reading = route(&Scope::new().role(Role::Reading));
    let writing = route(&Scope::new().role(Role::Writing));

    // A transaction on the reading role: reads pass, a write is `ReadOnly`, and nothing is stored.
    let out: Result<i64> = reading
        .transaction(async |tx| {
            let n = Thing::query().count().on(tx).await?;
            Thing::new().set(Thing::name, "x").create().on(tx).await?;
            Ok(n)
        })
        .await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");
    assert_eq!(Thing::query().count().on(&db).await.unwrap(), 0);
    // A transaction on the writing role writes and commits; the reading role sees it.
    writing
        .transaction(async |tx| {
            Thing::new()
                .set(Thing::name, "kept")
                .create()
                .on(tx)
                .await?;
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
    assert_eq!(Thing::query().count().on(&reading).await.unwrap(), 1);
    // A writing role under `preventing_writes` refuses in its transaction too, and rolls back.
    let prevented = route(&Scope::new().role(Role::Writing).preventing_writes(true));
    let out: Result<()> = prevented
        .transaction(async |tx| {
            Thing::new()
                .set(Thing::name, "no")
                .create()
                .on(tx)
                .await
                .map(|_| ())
        })
        .await;
    assert!(matches!(out, Err(Error::ReadOnly { .. })), "{out:?}");
    assert_eq!(Thing::query().count().on(&db).await.unwrap(), 1);

    // One rule: `Db::connected_to(Reading)` refuses the way a reading `Routed` does.
    assert!(reading.is_preventing_writes() && !writing.is_preventing_writes());
    assert!(prevented.is_preventing_writes());

    // DatabaseSelector: a read within the delay of the last write goes to the primary.
    let at = |s: i64| chrono::DateTime::from_timestamp(s, 0).unwrap();
    let session = DatabaseSelector::new(Duration::from_secs(2));
    assert_eq!(session.role(at(100), true), Role::Reading);
    assert_eq!(session.role(at(100), false), Role::Writing);
    let wrote = session.after_write(at(100));
    assert_eq!(wrote.last_write(), Some(at(100)));
    assert_eq!(wrote.role(at(101), true), Role::Writing);
    assert_eq!(wrote.role(at(102), true), Role::Reading);
    assert_eq!(wrote.role(at(500), true), Role::Reading);
    assert_eq!(wrote.role(at(500), false), Role::Writing);
    // The scope it builds routes: a delayed read is the writing executor and a late one the reading one,
    // and both refuse writes (Rails' `Resolver#read` is `connected_to(.., prevent_writes: true)`).
    assert!(route(&wrote.scope(at(101), true)).is_preventing_writes());
    assert!(!route(&wrote.scope(at(101), false)).is_preventing_writes());
    assert!(route(&wrote.scope(at(103), true)).is_preventing_writes());
    // A write request is not read-only even after a long quiet.
    assert!(!route(&session.scope(at(900), false)).is_preventing_writes());
}

#[tokio::test]
async fn sqlite_roles() {
    let dir = scratch::path(format!("xc_rroles_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/r.sqlite3?mode=rwc", dir.display());
    run(
        &url,
        &["CREATE TABLE xc_rr_things (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"],
    )
    .await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postgres_roles() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    run(
        &url,
        &[
            "DROP TABLE IF EXISTS xc_rr_things",
            "CREATE TABLE xc_rr_things (id bigserial PRIMARY KEY, name text NOT NULL)",
        ],
    )
    .await;
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE xc_rr_things")
        .run()
        .on(&db)
        .await
        .unwrap();
}
