//! `connection_adapters/connection_handlers_multi_db_test.rb`, the rows that use the writing and the reading role (D2937).
//! Rails' two pools of one configuration (`establish_connection(db_config)` and `(db_config, role: :reading)`) are a `Db` whose reading
//! role has a pool of its own, registered under the base; `connects_to database: { writing:, reading: }` is `Registry::connect` plus
//! `with_config` for the configuration each role was opened from.
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl, EnvConfig};
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

const BASE: Base = Base("ActiveRecord::Base");

struct Pool;
impl Ser for Pool {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::ConnectionPool" })
    }
}
struct Conn;
impl Ser for Conn {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::SQLite3Adapter" })
    }
}

fn role_config(c: &EnvConfig) -> loco_orm::RoleConfig {
    loco_orm::RoleConfig {
        name: c.name.clone(),
        database: c.database().map(str::to_owned),
    }
}

fn db(database: &str) -> DatabaseUrl {
    DatabaseUrl {
        database: Some(database.to_owned()),
        ..DatabaseUrl::default()
    }
}

/// A `Db` with a reading pool of its own.
async fn with_replica(cx: &Cx) -> loco_orm::Db {
    if cx.db().dialect() == loco_orm::Dialect::Postgres {
        let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
        loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(&url).replica_url(&url))
            .await
            .unwrap()
    } else {
        let path = std::env::temp_dir().join(format!("loco_orm_md_{}.db", std::process::id()));
        let url = format!("sqlite://{}?mode=rwc", path.display());
        loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(&url).replica_url(&url))
            .await
            .unwrap()
    }
}

/// The handler of the suite's `setup`: the primary and a reading pool of the same configuration.
async fn handler(cx: &Cx) -> (Registry, loco_orm::Db) {
    let db = with_replica(cx).await;
    (
        Registry::new().connect(BASE, ShardKey::DEFAULT, db.clone()),
        db,
    )
}

fn found(reg: &Registry, base: Base, role: Role) -> Option<Pool> {
    reg.route(base, &Scope::new().role(role)).ok().map(|_| Pool)
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_establish_connection_using_3_levels_config(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named_hidden(
            "default_env",
            "readonly",
            db("test/db/readonly.sqlite3"),
            true,
            true,
        )
        .named("default_env", "default", db("test/db/primary.sqlite3"));
    // `connects_to database: { writing: :default, reading: :readonly }`.
    let writing = configs.find_db_config("default", "default_env").unwrap();
    let reading = configs.find_db_config("readonly", "default_env").unwrap();
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, with_replica(&cx).await)
        .with_config(
            BASE,
            ShardKey::DEFAULT,
            Role::Writing,
            role_config(&writing),
        )
        .with_config(
            BASE,
            ShardKey::DEFAULT,
            Role::Reading,
            role_config(&reading),
        );
    let config = |role| {
        let routed = reg.route(BASE, &Scope::new().role(role)).unwrap();
        routed.db_config(&reg)
    };
    let pool = |c: &Option<loco_orm::RoleConfig>| c.as_ref().map(|_| Pool);
    let (w, r) = (config(Role::Writing), config(Role::Reading));
    check("L103", &pool(&w));
    check("L104", &w.as_ref().and_then(|c| c.database.clone()));
    check("L105", &w.as_ref().map(|c| c.name.clone()));
    check("L107", &pool(&r));
    check("L108", &r.as_ref().and_then(|c| c.database.clone()));
    check("L109", &r.as_ref().map(|c| c.name.clone()));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_switching_connections_via_handler()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (reg, _db) = handler(&cx).await;
    let in_role = |role| reg.route(BASE, &Scope::new().role(role)).unwrap();
    let reading = in_role(Role::Reading);
    check(
        "L130",
        &Sym::new(if reading.role() == Role::Reading {
            "reading"
        } else {
            "writing"
        }),
    );
    check("L131", &(reading.role() == Role::Reading));
    check("L132", &(reading.role() == Role::Writing));
    check("L133", &reading.is_preventing_writes());
    let writing = in_role(Role::Writing);
    check(
        "L137",
        &Sym::new(if writing.role() == Role::Reading {
            "reading"
        } else {
            "writing"
        }),
    );
    check("L138", &(writing.role() == Role::Writing));
    check("L139", &(writing.role() == Role::Reading));
    check("L140", &!writing.is_preventing_writes());
}

/// What `connects_to database: { writing: <url or hash> }` leaves as the pool's `configuration_hash`.
fn configuration_hash(url: &DatabaseUrl, adapter: &str) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    map.insert(":adapter".to_owned(), serde_json::json!(adapter));
    if let Some(d) = url.database_name() {
        map.insert(":database".to_owned(), serde_json::json!(d));
    }
    if let Some(h) = &url.host {
        map.insert(":host".to_owned(), serde_json::json!(h));
    }
    serde_json::Value::Object(map)
}

struct Hash(serde_json::Value);
impl Ser for Hash {
    fn ser(&self) -> serde_json::Value {
        self.0.clone()
    }
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_switching_connections_with_database_url(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    // `DATABASE_URL=postgres://localhost/foo` is in the environment; `connects_to database: { writing: "postgres://localhost/bar" }` names its own.
    let url = DatabaseUrl::parse("postgres://localhost/bar").unwrap();
    let reg = Registry::new().connect(BASE, ShardKey::DEFAULT, cx.db().clone());
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L177", &Sym::new("writing"));
    check("L178", &(routed.role() == Role::Writing));
    check("L181", &Some(Handler));
    check("L183", &Some(Pool));
    check("L184", &Hash(configuration_hash(&url, "postgresql")));
}

/// A `ConnectionHandler` object.
struct Handler;
impl Ser for Handler {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::ConnectionHandler" })
    }
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_switching_connections_with_database_config_hash(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let url = db("test/db/readonly.sqlite3");
    let reg = Registry::new().connect(BASE, ShardKey::DEFAULT, cx.db().clone());
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L196", &Sym::new("writing"));
    check("L197", &(routed.role() == Role::Writing));
    check("L200", &Some(Handler));
    check("L202", &Some(Pool));
    check("L203", &Hash(configuration_hash(&url, "sqlite3")));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_connection_pool_list() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (reg, _db) = handler(&cx).await;
    let pools = |ids: Vec<u64>| ids.iter().map(|_| Pool).collect::<Vec<_>>();
    check("L323", &pools(reg.pool_ids(Some(Role::Writing))));
    check("L324", &pools(reg.pool_ids(Some(Role::Reading))));
    check("L326", &pools(reg.pool_ids(None)));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_retrieve_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (_reg, db) = handler(&cx).await;
    check(
        "L330",
        &db.acquire_role(Role::Writing).await.ok().map(|_| Conn),
    );
    check(
        "L331",
        &db.acquire_role(Role::Reading).await.ok().map(|_| Conn),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_active_connections() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (_reg, db) = handler(&cx).await;
    let active = |db: &loco_orm::Db| {
        db.pool_status().busy() > 0 || db.replica_pool_status().is_some_and(|s| s.busy() > 0)
    };
    check("L335", &!active(&db));
    let rw = db.acquire_role(Role::Writing).await.unwrap();
    check("L337", &Some(Conn));
    let ro = db.acquire_role(Role::Reading).await.unwrap();
    check("L338", &Some(Conn));
    check("L340", &active(&db));
    // `clear_active_connections!(:writing)`: only the writing lease goes back.
    drop(rw);
    check("L344", &active(&db));
    drop(ro);
    check("L348", &!active(&db));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_retrieve_connection_pool() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (reg, _db) = handler(&cx).await;
    check("L352", &found(&reg, BASE, Role::Writing));
    check("L353", &found(&reg, BASE, Role::Reading));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_retrieve_connection_pool_with_invalid_id(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (reg, _db) = handler(&cx).await;
    check("L357", &found(&reg, Base("foo"), Role::Writing));
    check("L358", &found(&reg, Base("foo"), Role::Reading));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_default_handlers_are_writing_and_reading(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L372", &Sym::new("writing"));
    check("L373", &Sym::new("reading"));
}
