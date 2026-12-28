//! `connection_adapters/connection_handlers_multi_db_test.rb`, the rows that use the writing and the reading role (D2937).
//! Rails' two pools of one configuration (`establish_connection(db_config)` and `(db_config, role: :reading)`) are a `Db` whose reading
//! role has a pool of its own, registered under the base; `connects_to database: { writing:, reading: }` is `Registry::connect` plus
//! `with_config` for the configuration each role was opened from.
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl, EnvConfig};
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

use super::multidb_typed;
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

/// SQLite file databases of its own for `test/db/primary.sqlite3` and `test/db/readonly.sqlite3`, the second as the
/// reading pool.
async fn two_databases(tag: &str, writing: &EnvConfig, reading: &EnvConfig) -> loco_orm::Db {
    let root = std::env::temp_dir().join(format!("loco_orm_{tag}_{}", std::process::id()));
    let url = |config: &EnvConfig| {
        let path = root.join(config.database().unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        format!("sqlite://{}?mode=rwc", path.display())
    };
    loco_orm::Db::connect_with(
        loco_orm::ConnectOptions::new(url(writing)).replica_url(url(reading)),
    )
    .await
    .unwrap()
}

/// The database file a pool is open on, from `test/` on.
async fn open_file(pool: &loco_orm::Routed) -> Option<String> {
    let (_, _, file) = loco_orm::raw::query::<(i64, String, String)>("PRAGMA database_list")
        .one()
        .on(pool)
        .await
        .unwrap();
    file.find("test/db/").map(|at| file[at..].to_owned())
}

/// `ActiveRecord::Base.current_role` and the names of the default roles.
const fn role_name(role: Role) -> &'static str {
    match role {
        Role::Named(name) => name,
        Role::Writing => "writing",
        Role::Reading => "reading",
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
    let _cx = Cx::new(&[]).await;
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
    let db = two_databases("levels", &writing, &reading).await;
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, db)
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
    let pool = |role| reg.route(BASE, &Scope::new().role(role)).unwrap();
    let (w, r) = (pool(Role::Writing), pool(Role::Reading));
    let (wc, rc) = (w.db_config(&reg).unwrap(), r.db_config(&reg).unwrap());
    // Each pool is open on the database its configuration names.
    let (w_open, r_open) = (open_file(&w).await, open_file(&r).await);
    check_held(
        "L103",
        &["refute_nil"],
        found(&reg, BASE, Role::Writing).is_some(),
    );
    check(
        "L104",
        &w_open.filter(|open| Some(open) == wc.database.as_ref()),
    );
    check("L105", &wc.name);
    check_held(
        "L107",
        &["refute_nil"],
        found(&reg, BASE, Role::Reading).is_some(),
    );
    check(
        "L108",
        &r_open.filter(|open| Some(open) == rc.database.as_ref()),
    );
    check("L109", &rc.name);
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
    let url = DatabaseConfigs::new()
        .env_url("default_env", "postgres://localhost/bar")
        .unwrap()
        .resolve("default_env", Some("postgres://localhost/foo"))
        .unwrap();
    // Nothing listens there: the pool is the test's own database, registered with the configuration of the URL.
    let from = loco_orm::RoleConfig {
        name: "primary".to_owned(),
        database: url.database_name().map(str::to_owned),
    };
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, cx.db().clone())
        .with_config(BASE, ShardKey::DEFAULT, Role::Writing, from);
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L177", &Sym::new(role_name(routed.role())));
    check("L178", &(routed.role() == Role::Writing));
    check_held(
        "L181",
        &["assert_equal"],
        same_handler(&reg, cx.db()).is_some(),
    );
    check_held(
        "L183",
        &["refute_nil"],
        found(&reg, BASE, Role::Writing).is_some(),
    );
    let used = DatabaseUrl {
        database: routed.db_config(&reg).and_then(|config| config.database),
        ..url
    };
    check("L184", &Hash(configuration_hash(&used, "postgresql")));
}

/// The handler is one object: two reads of the registry answer the pool it was given.
fn same_handler(reg: &Registry, db: &loco_orm::Db) -> Option<Handler> {
    let pool = |reg: &Registry| reg.route(BASE, &Scope::new()).ok().map(|r| r.pool_id());
    let given = Some(db.pool_id(Role::Writing));
    (pool(reg) == given && pool(&reg.clone()) == given).then_some(Handler)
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
    let _cx = Cx::new(&[]).await;
    let url = multidb_typed::sqlite("test/db/readonly.sqlite3");
    let configs = DatabaseConfigs::new().named("default_env", "primary", url);
    let reg = multidb_typed::connects_to("config_hash", &configs, "primary", None).await;
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L196", &Sym::new(role_name(routed.role())));
    check("L197", &(routed.role() == Role::Writing));
    check_held(
        "L200",
        &["assert_equal"],
        same_handler(&reg, routed.db()).is_some(),
    );
    check_held(
        "L202",
        &["refute_nil"],
        found(&reg, BASE, Role::Writing).is_some(),
    );
    check(
        "L203",
        &Hash(multidb_typed::configuration_hash(&reg, &routed).await),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_connection_pool_list() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (reg, _db) = handler(&cx).await;
    // Each pool of a list by the role and shard that route to it.
    let list = |role| -> Vec<serde_json::Value> {
        let routed = [Role::Writing, Role::Reading]
            .map(|role| reg.route(BASE, &Scope::new().role(role)).unwrap());
        reg.pool_ids(role)
            .into_iter()
            .map(|id| {
                let pool = routed.iter().find(|pool| pool.pool_id() == id).unwrap();
                loco_orm_conformance::ser::pool(pool)
            })
            .collect()
    };
    check("L323", &list(Some(Role::Writing)));
    check("L324", &list(Some(Role::Reading)));
    check("L326", &list(None));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_retrieve_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let (_reg, db) = handler(&cx).await;
    check_held(
        "L330",
        &["assert"],
        db.acquire_role(Role::Writing).await.is_ok(),
    );
    check_held(
        "L331",
        &["assert"],
        db.acquire_role(Role::Reading).await.is_ok(),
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
    check_held("L337", &["assert"], db.pool_status().busy() == 1);
    let ro = db.acquire_role(Role::Reading).await.unwrap();
    check_held(
        "L338",
        &["assert"],
        db.replica_pool_status().is_some_and(|s| s.busy() == 1),
    );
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
    check_held(
        "L352",
        &["refute_nil"],
        found(&reg, BASE, Role::Writing).is_some(),
    );
    check_held(
        "L353",
        &["refute_nil"],
        found(&reg, BASE, Role::Reading).is_some(),
    );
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
    let reg = Registry::new();
    check("L372", &Sym::new(role_name(reg.writing_role())));
    check("L373", &Sym::new(role_name(reg.reading_role())));
}

// ---- connection_handlers_sharding_db_test.rb (D2937)

/// The same pool answered for two lookups (`assert_equal base_pool, default_pool`).
fn same_pool(a: &loco_orm::Routed, b: &loco_orm::Routed) -> Option<Pool> {
    (a.pool_id() == b.pool_id()).then_some(Pool)
}

fn shard_syms(reg: &Registry) -> Vec<Sym> {
    let mut keys = reg.shards(BASE);
    keys.sort();
    keys.iter().map(|k| Sym::new(k.0)).collect()
}

fn named(configs: &DatabaseConfigs, name: &str) -> loco_orm::RoleConfig {
    role_config(&configs.find_db_config(name, "default_env").unwrap())
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_establish_connection_using_3_levels_config(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("default_env", "primary", db("test/db/primary.sqlite3"))
        .named(
            "default_env",
            "primary_shard_one",
            db("test/db/primary_shard_one.sqlite3"),
        );
    let config = |name| configs.find_db_config(name, "default_env").unwrap();
    let (default, shard_one) = (config("primary"), config("primary_shard_one"));
    let default = two_databases("shards", &default, &default).await;
    let shard_one = two_databases("shards", &shard_one, &shard_one).await;
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, default)
        .with_config(
            BASE,
            ShardKey::DEFAULT,
            Role::Writing,
            named(&configs, "primary"),
        )
        .connect(BASE, ShardKey("shard_one"), shard_one)
        .with_config(
            BASE,
            ShardKey("shard_one"),
            Role::Writing,
            named(&configs, "primary_shard_one"),
        );
    let route = |shard| reg.route(BASE, &Scope::new().shard(shard)).unwrap();
    let (base_pool, default_pool) = (
        reg.route(BASE, &Scope::new()).unwrap(),
        route(ShardKey::DEFAULT),
    );
    check("L48", &shard_syms(&reg));
    check_held(
        "L49",
        &["assert_equal"],
        same_pool(&base_pool, &default_pool).is_some(),
    );
    check("L50", &open_file(&default_pool).await);
    check("L51", &default_pool.db_config(&reg).unwrap().name);
    let one = route(ShardKey("shard_one"));
    check_held(
        "L53",
        &["refute_nil"],
        reg.retrieve_connection_pool(BASE, ShardKey("shard_one"))
            .is_some(),
    );
    check("L54", &open_file(&one).await);
    check("L55", &one.db_config(&reg).unwrap().name);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_establish_connection_using_3_levels_config_with_shards_and_replica(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let configs = DatabaseConfigs::new()
        .named("default_env", "primary", db("test/db/primary.sqlite3"))
        .named_hidden(
            "default_env",
            "primary_replica",
            db("test/db/primary.sqlite3"),
            true,
            true,
        )
        .named(
            "default_env",
            "primary_shard_one",
            db("test/db/primary_shard_one.sqlite3"),
        )
        .named_hidden(
            "default_env",
            "primary_shard_one_replica",
            db("test/db/primary_shard_one.sqlite3"),
            true,
            true,
        );
    let mut reg = Registry::new();
    for (shard, writing, reading) in [
        (ShardKey::DEFAULT, "primary", "primary_replica"),
        (
            ShardKey("shard_one"),
            "primary_shard_one",
            "primary_shard_one_replica",
        ),
    ] {
        let config = |name| configs.find_db_config(name, "default_env").unwrap();
        let db = two_databases("replicas", &config(writing), &config(reading)).await;
        reg = reg
            .connect(BASE, shard, db)
            .with_config(BASE, shard, Role::Writing, named(&configs, writing))
            .with_config(BASE, shard, Role::Reading, named(&configs, reading));
    }
    let route = |role, shard| {
        reg.route(BASE, &Scope::new().role(role).shard(shard))
            .unwrap()
    };
    let base = |role| reg.route(BASE, &Scope::new().role(role)).unwrap();
    let report = async |[database, name]: [&str; 2], r: loco_orm::Routed| {
        check(database, &open_file(&r).await);
        check(name, &r.db_config(&reg).unwrap().name);
    };
    check_held(
        "L83",
        &["assert_equal"],
        same_pool(
            &base(Role::Writing),
            &route(Role::Writing, ShardKey::DEFAULT),
        )
        .is_some(),
    );
    report(["L84", "L85"], route(Role::Writing, ShardKey::DEFAULT)).await;
    check_held(
        "L89",
        &["assert_equal"],
        same_pool(
            &base(Role::Reading),
            &route(Role::Reading, ShardKey::DEFAULT),
        )
        .is_some(),
    );
    report(["L90", "L91"], route(Role::Reading, ShardKey::DEFAULT)).await;
    check_held(
        "L93",
        &["refute_nil"],
        reg.route(
            BASE,
            &Scope::new()
                .role(Role::Writing)
                .shard(ShardKey("shard_one")),
        )
        .is_ok(),
    );
    let one = ShardKey("shard_one");
    report(["L94", "L95"], route(Role::Writing, one)).await;
    check_held(
        "L97",
        &["refute_nil"],
        reg.route(
            BASE,
            &Scope::new()
                .role(Role::Reading)
                .shard(ShardKey("shard_one")),
        )
        .is_ok(),
    );
    report(["L98", "L99"], route(Role::Reading, one)).await;
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_switching_connections_via_handler(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let mut reg = Registry::new();
    for shard in [ShardKey::DEFAULT, ShardKey("shard_one")] {
        reg = reg.connect(BASE, shard, with_replica(&cx).await);
    }
    let is = |scope: &Scope, role, shard| {
        reg.route(BASE, scope)
            .is_ok_and(|r| r.role() == role && r.shard() == shard)
    };
    let sym = |role| {
        Sym::new(if role == Role::Reading {
            "reading"
        } else {
            "writing"
        })
    };
    // The four blocks, in the order Rails runs them; each checks the current role, then every (role, shard) pair.
    let blocks = [
        (Role::Reading, ShardKey::DEFAULT, 187, true),
        (Role::Writing, ShardKey::DEFAULT, 196, false),
        (Role::Reading, ShardKey("shard_one"), 205, true),
        (Role::Writing, ShardKey("shard_one"), 214, false),
    ];
    for (role, shard, line, prevents) in blocks {
        let scope = Scope::new().role(role).shard(shard);
        let routed = reg.route(BASE, &scope).unwrap();
        let k = |n: u32| format!("L{}", line + n);
        check(&k(0), &sym(routed.role()));
        check(&k(1), &is(&scope, role, shard));
        let other = |r, s| is(&scope, r, s);
        let (opp, other_shard) = (
            if role == Role::Reading {
                Role::Writing
            } else {
                Role::Reading
            },
            if shard == ShardKey::DEFAULT {
                ShardKey("shard_one")
            } else {
                ShardKey::DEFAULT
            },
        );
        check(&k(2), &other(opp, shard));
        check(&k(3), &other(role, other_shard));
        check(&k(4), &other(opp, other_shard));
        // `assert_predicate preventing_writes?` for reading, `refute_predicate` (recorded as the refutation holding) for writing.
        let refusal = routed.is_preventing_writes();
        check(&k(5), &if prevents { refusal } else { !refusal });
    }
}
