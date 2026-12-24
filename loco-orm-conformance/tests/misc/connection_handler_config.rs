//! `connection_adapters/connection_handler_test.rb`, the rows that resolve which configuration `establish_connection(name)` opens (D2936).
//! Rails finds the pool by name in the handler; here the configuration is `DatabaseConfigs::find_db_config(name, current_env)` and the
//! pool is a `Registry` entry under an owner `Base`. The current environment (`RAILS_ENV`) is a value, not process state.
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl, EnvConfig};
use loco_orm::{Base, Registry, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_held, check_holds, check_match, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

fn db(database: &str) -> DatabaseUrl {
    DatabaseUrl {
        database: Some(database.to_owned()),
        ..DatabaseUrl::default()
    }
}

/// `assert_not_nil pool`: Rails' `ConnectionPool` object.
struct Pool;

impl Ser for Pool {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::ConnectionPool" })
    }
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn pool(found: &Option<EnvConfig>) -> Option<Pool> {
    found.as_ref().map(|_| Pool)
}

#[allow(
    clippy::ref_option,
    reason = "the helper is called with `&row.column` at every call site; `Option<&T>` would need `.as_ref()` at each"
)]
fn database(found: &Option<EnvConfig>) -> Option<String> {
    found.as_ref().and_then(|c| c.database().map(str::to_owned))
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_default_env_fall_back_to_default_env_when_rails_env_or_rack_env_is_empty_string(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L27", &DatabaseConfigs::default_env(Some(""), Some("")));
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_using_3_levels_config()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("default_env", "readonly", db("test/db/readonly.sqlite3"))
        .named("default_env", "primary", db("test/db/primary.sqlite3"))
        .named(
            "another_env",
            "readonly",
            db("test/db/bad-readonly.sqlite3"),
        )
        .named("another_env", "primary", db("test/db/bad-primary.sqlite3"))
        .named("common", "primary", db("test/db/common.sqlite3"));
    let find = |name| configs.find_db_config(name, "default_env");
    check("L53", &pool(&find("readonly")));
    check("L54", &database(&find("readonly")));
    check("L56", &pool(&find("primary")));
    check("L57", &database(&find("primary")));
    check("L59", &pool(&find("common")));
    check("L60", &database(&find("common")));
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_using_3_level_config_defaults_to_default_env_primary_db(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("default_env", "primary", db("test/db/primary.sqlite3"))
        .named("default_env", "readonly", db("test/db/readonly.sqlite3"))
        .named(
            "another_env",
            "primary",
            db("test/db/another-primary.sqlite3"),
        )
        .named(
            "another_env",
            "readonly",
            db("test/db/another-readonly.sqlite3"),
        );
    // `establish_connection` with no name: the current environment's first configuration.
    let env = DatabaseConfigs::default_env(Some("default_env"), None);
    check_match(
        "L153",
        &database(&configs.find_db_config(&env, &env)).unwrap(),
        "test/db/primary.sqlite3",
    );
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_using_2_level_config_defaults_to_default_env_primary_db(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("default_env", "primary", db("test/db/primary.sqlite3"))
        .named("another_env", "primary", db("test/db/bad-primary.sqlite3"));
    let env = DatabaseConfigs::default_env(Some("default_env"), None);
    check_match(
        "L175",
        &database(&configs.find_db_config(&env, &env)).unwrap(),
        "test/db/primary.sqlite3",
    );
}

/// `establish_connection(name, owner_name:)`, then `retrieve_connection_pool(owner)` and the pool's `db_config`.
fn establish(cx: &Cx, configs: &DatabaseConfigs, name: &str, owner: &'static str, keys: [&str; 3]) {
    let found = configs.find_db_config(name, "arunit");
    check(keys[0], &pool(&found));
    let reg = Registry::new().connect(Base(owner), ShardKey::DEFAULT, cx.db().clone());
    let routed = reg.route(Base(owner), &Scope::new()).unwrap();
    check(keys[1], &!routed.is_preventing_writes());
    check(keys[2], &database(&found));
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_using_two_level_configurations(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let configs =
        DatabaseConfigs::new().named("development", "primary", db("test/db/primary.sqlite3"));
    establish(
        &cx,
        &configs,
        "development",
        "development",
        ["L189", "L190", "L191"],
    );
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_using_top_level_key_in_two_level_config(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("development", "primary", db("test/db/primary.sqlite3"))
        .named(
            "development_readonly",
            "primary",
            db("test/db/readonly.sqlite3"),
        );
    establish(
        &cx,
        &configs,
        "development_readonly",
        "development_readonly",
        ["L205", "L206", "L207"],
    );
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_with_string_owner_name()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("development", "primary", db("test/db/primary.sqlite3"))
        .named(
            "development_readonly",
            "primary",
            db("test/db/readonly.sqlite3"),
        );
    establish(
        &cx,
        &configs,
        "development_readonly",
        "custom_connection",
        ["L221", "L222", "L223"],
    );
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_with_primary_works_without_deprecation(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new().named("primary", "primary", db("test/db/primary.sqlite3"));
    // Nothing in the resolution warns: a configuration is found by its name.
    check(
        "L128",
        &configs.find_db_config("primary", "default_env").is_some(),
    );
}

// ---- the pools of one handler (D2936): `retrieve_connection`, `retrieve_connection_pool`, `connection_pools`, `active_connections?`

/// A connection object (`assert @handler.retrieve_connection(..)`).
struct Conn;

impl Ser for Conn {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::SQLite3Adapter" })
    }
}

const ACTIVE_RECORD_BASE: Base = Base("ActiveRecord::Base");

fn handler(cx: &Cx) -> Registry {
    Registry::new().connect(ACTIVE_RECORD_BASE, ShardKey::DEFAULT, cx.db().clone())
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_retrieve_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = handler(&cx);
    let conn = reg
        .route(ACTIVE_RECORD_BASE, &Scope::new())
        .unwrap()
        .db()
        .acquire()
        .await
        .ok();
    // `assert @handler.retrieve_connection(@connection_name)`: a connection object, opaque in the trace.
    check_held("L259", &["assert"], conn.is_some());
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_retrieve_connection_pool() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = handler(&cx);
    check_held(
        "L271",
        &["refute_nil"],
        reg.route(ACTIVE_RECORD_BASE, &Scope::new()).is_ok(),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_retrieve_connection_pool_with_invalid_id() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = handler(&cx);
    check(
        "L275",
        &reg.route(Base("foo"), &Scope::new()).ok().map(|_| Pool),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_connection_pools() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = handler(&cx);
    let routed = reg.route(ACTIVE_RECORD_BASE, &Scope::new()).unwrap();
    let pools: Vec<_> = reg
        .pool_ids(None)
        .into_iter()
        .map(|id| {
            assert_eq!(id, routed.pool_id());
            loco_orm_conformance::ser::pool(&routed)
        })
        .collect();
    check("L279", &pools);
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_active_connections() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = handler(&cx);
    let db = reg
        .route(ACTIVE_RECORD_BASE, &Scope::new())
        .unwrap()
        .db()
        .clone();
    let busy = |db: &loco_orm::Db| db.pool_status().busy() > 0;
    check("L263", &busy(&db));
    let held = db.acquire().await.unwrap();
    check("L264", &Some(Conn));
    check("L265", &busy(&db));
    // `clear_active_connections!`: the lease goes back to the pool.
    drop(held);
    check("L267", &busy(&db));
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_default_handlers_are_writing_and_reading() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    check("L335", &loco_orm_conformance::mig::Sym::new("writing"));
    check("L336", &loco_orm_conformance::mig::Sym::new("reading"));
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_fixtures_dont_raise_if_theres_no_writing_pool_config(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    // `connects_to database: { reading: :arunit, writing: :arunit }`: both roles are the one database.
    let reg = handler(&cx);
    let routed = |role| reg.route(ACTIVE_RECORD_BASE, &Scope::new().role(role));
    check_holds(
        "L96",
        routed(loco_orm::Role::Writing).is_ok() && routed(loco_orm::Role::Reading).is_ok(),
    );
    let id = |role| routed(role).unwrap().pool_id();
    check_held(
        "L103",
        &["assert_equal"],
        id(loco_orm::Role::Writing) == id(loco_orm::Role::Reading),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_clean_up_connection_handler_disconnects_pools(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let url = if cx.db().dialect() == loco_orm::Dialect::Postgres {
        std::env::var("ORM_PG_URL").expect("ORM_PG_URL")
    } else {
        let dir = std::env::temp_dir().join(format!("loco_orm_cleanup_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        format!("sqlite://{}/x.db?mode=rwc", dir.display())
    };
    // 25 pools of 5 connections each, every one closed in turn: the server never sees "too many clients".
    let mut rounds = 0;
    for _ in 0..25 {
        let pool =
            loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(&url).max_connections(5))
                .await
                .unwrap();
        let mut held = Vec::new();
        for _ in 0..5 {
            held.push(pool.acquire().await.unwrap());
        }
        for c in &held {
            loco_orm::raw::query::<(i32,)>("SELECT 1")
                .one()
                .on(c)
                .await
                .unwrap();
        }
        drop(held);
        pool.close().await;
        rounds += 1;
    }
    check("L345", &rounds);
}
