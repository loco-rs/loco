//! `connection_adapters/connection_handler_test.rb`, the rows that resolve which configuration `establish_connection(name)` opens (D2936).
//! Rails finds the pool by name in the handler; here the configuration is `DatabaseConfigs::find_db_config(name, current_env)` and the
//! pool is a `Registry` entry under an owner `Base`, opened from that configuration and read back by the owner's name. The current environment (`RAILS_ENV`) is a value, not process state.
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl, EnvConfig};
use loco_orm::{Base, ConnectOptions, Db, Registry, Role, RoleConfig, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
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

/// `handler.establish_connection(name, owner_name:)`: a pool on the configuration `name` finds in `env`, under `owner`. Like Rails'
/// pool it opens no connection until one is asked for.
async fn establish(
    registry: Registry,
    configs: &DatabaseConfigs,
    (name, env): (&str, &str),
    owner: Base,
) -> Registry {
    let config = configs.find_db_config(name, env).expect("a configuration");
    let database = config.database().expect("a database");
    let options = ConnectOptions::new(format!("sqlite://{database}")).lazy_pool(true);
    let role_config = RoleConfig {
        name: config.name.clone(),
        database: Some(database.to_owned()),
    };
    registry
        .connect(
            owner,
            ShardKey::DEFAULT,
            Db::connect_with(options).await.unwrap(),
        )
        .with_config(owner, ShardKey::DEFAULT, Role::Writing, role_config)
}

/// `handler.retrieve_connection_pool(owner)`
fn pool(registry: &Registry, owner: &'static str) -> Option<Pool> {
    registry
        .retrieve_connection_pool(Base(owner), ShardKey::DEFAULT)
        .map(|_| Pool)
}

/// `pool.db_config.database`
fn database(registry: &Registry, owner: &'static str) -> Option<String> {
    let routed = registry.route(Base(owner), &Scope::new()).ok()?;
    routed.db_config(registry)?.database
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
    let mut handler = Registry::new();
    for name in ["common", "primary", "readonly"] {
        handler = establish(handler, &configs, (name, "default_env"), Base(name)).await;
    }
    check_held("L53", &["refute_nil"], pool(&handler, "readonly").is_some());
    check("L54", &database(&handler, "readonly"));
    check_held("L56", &["refute_nil"], pool(&handler, "primary").is_some());
    check("L57", &database(&handler, "primary"));
    check_held("L59", &["refute_nil"], pool(&handler, "common").is_some());
    check("L60", &database(&handler, "common"));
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
    let handler = establish(Registry::new(), &configs, (&env, &env), ACTIVE_RECORD_BASE).await;
    check_match(
        "L153",
        &database(&handler, ACTIVE_RECORD_BASE.0).unwrap(),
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
    let handler = establish(Registry::new(), &configs, (&env, &env), ACTIVE_RECORD_BASE).await;
    check_match(
        "L175",
        &database(&handler, ACTIVE_RECORD_BASE.0).unwrap(),
        "test/db/primary.sqlite3",
    );
}

/// `establish_connection(name, owner_name:)`, then `retrieve_connection_pool(owner)`: the pool, that its connections may write, and
/// its `db_config`.
async fn established(configs: &DatabaseConfigs, name: &str, owner: &'static str, keys: [&str; 3]) {
    let handler = establish(Registry::new(), configs, (name, "arunit"), Base(owner)).await;
    check_held(keys[0], &["refute_nil"], pool(&handler, owner).is_some());
    let routed = handler.route(Base(owner), &Scope::new()).unwrap();
    check(keys[1], &!routed.is_preventing_writes());
    check(keys[2], &database(&handler, owner));
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_using_two_level_configurations(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs =
        DatabaseConfigs::new().named("development", "primary", db("test/db/primary.sqlite3"));
    established(
        &configs,
        "development",
        "development",
        ["L189", "L190", "L191"],
    )
    .await;
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_using_top_level_key_in_two_level_config(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("development", "primary", db("test/db/primary.sqlite3"))
        .named(
            "development_readonly",
            "primary",
            db("test/db/readonly.sqlite3"),
        );
    established(
        &configs,
        "development_readonly",
        "development_readonly",
        ["L205", "L206", "L207"],
    )
    .await;
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_with_string_owner_name()
{
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("development", "primary", db("test/db/primary.sqlite3"))
        .named(
            "development_readonly",
            "primary",
            db("test/db/readonly.sqlite3"),
        );
    established(
        &configs,
        "development_readonly",
        "custom_connection",
        ["L221", "L222", "L223"],
    )
    .await;
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_establish_connection_with_primary_works_without_deprecation(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let root = std::env::temp_dir().join(format!("loco_orm_primary_{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("primary.sqlite3?mode=rwc").display().to_string();
    let configs = DatabaseConfigs::new().named("primary", "primary", db(&file));
    // The name "primary" is an owner like any other: its connection is retrieved and its pool removed.
    let primary = Base("primary");
    let handler = establish(
        Registry::new(),
        &configs,
        ("primary", "default_env"),
        primary,
    )
    .await;
    let retrieved = match handler.retrieve_connection_pool(primary, ShardKey::DEFAULT) {
        Some(pool) => pool.acquire().await.is_ok(),
        None => false,
    };
    let handler = handler.remove_connection_pool(primary, ShardKey::DEFAULT);
    check("L128", &(retrieved && pool(&handler, "primary").is_none()));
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
        .map(|id| (id == routed.pool_id()).then(|| loco_orm_conformance::ser::pool(&routed)))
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
    check_held("L264", &["assert"], db.pool_status().busy() == 1);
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
    let name = |role| match role {
        Role::Writing => Sym::new("writing"),
        Role::Reading => Sym::new("reading"),
        Role::Named(name) => Sym::new(name),
    };
    let handler = Registry::new();
    check("L335", &name(handler.writing_role()));
    check("L336", &name(handler.reading_role()));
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
        routed(Role::Writing).is_ok() && routed(Role::Reading).is_ok(),
    );
    let id = |role| routed(role).unwrap().pool_id();
    check_held(
        "L103",
        &["assert_equal"],
        id(Role::Writing) == id(Role::Reading),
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
    // 25 pools of 5 connections each, registered for the reading role; before the next one the handler lets go of what
    // this one opened, so that the server never sees "too many clients". The pools themselves stay (`leaked_pools`).
    let (mut rounds, mut leaked) = (0, Vec::new());
    for _ in 0..25 {
        let options = ConnectOptions::new(&url).max_connections(5);
        let handler = Registry::new().connect_named(
            ACTIVE_RECORD_BASE,
            ShardKey::DEFAULT,
            "reading",
            Db::connect_with(options).await.unwrap(),
        );
        let reading = Scope::new().role(Role::Named("reading"));
        let pool = handler.route(ACTIVE_RECORD_BASE, &reading).unwrap();
        let pool = pool.db().clone();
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
        leaked.push(pool);
        rounds += usize::from(handler.disconnect_all().await == 5);
    }
    check("L345", &rounds);
}
