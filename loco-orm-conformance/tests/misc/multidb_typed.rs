//! `connection_handlers_multi_db_test.rb` and `connection_handlers_sharding_db_test.rb`, the `deferred(multidb-typed)` rows
//! that use the writing and the reading role (unit XN, D3306). `connects_to database: { writing:, reading: }` and
//! `shards: { .. }` are a `Registry` with a `Db` per shard (and a configuration per role, `with_config`); a `connected_to`
//! block is a `Scope`; `connection_pool.db_config` is `Routed::db_config`. A `ConnectionPool` and a `ConnectionHandler` are
//! Ruby objects the recorder keeps as opaque, so those assertions are skip-only; the database names, the shard order and the
//! rows read back are checked against the trace.
use loco_orm::raw;
use loco_orm::{Base, Registry, Role, RoleConfig, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_held, check_holds, rails_skipped};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;

const BASE: Base = Base("ActiveRecord::Base");

struct Pool;
impl Ser for Pool {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::ConnectionPool" })
    }
}
struct Handler;
impl Ser for Handler {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ "__opaque": "ActiveRecord::ConnectionAdapters::ConnectionHandler" })
    }
}

fn cfg(name: &str, database: &str) -> RoleConfig {
    RoleConfig {
        name: name.to_owned(),
        database: Some(database.to_owned()),
    }
}

fn role_sym(role: Role) -> Sym {
    Sym::new(if role == Role::Reading {
        "reading"
    } else {
        "writing"
    })
}

/// A registry whose one database serves the writing role under `config`.
fn writing(db: &loco_orm::Db, config: RoleConfig) -> Registry {
    Registry::new()
        .connect(BASE, ShardKey::DEFAULT, db.clone())
        .with_config(BASE, ShardKey::DEFAULT, Role::Writing, config)
}

/// `{ adapter: "sqlite3", database: .. }`: what the pool's `configuration_hash` holds for a SQLite configuration.
struct Hash(String);
impl Ser for Hash {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({ ":adapter": "sqlite3", ":database": self.0 })
    }
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_switching_connections_with_database_symbol_uses_default_role(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    // `connects_to(database: { writing: :animals })`: the role is `writing`, the pool is the `animals` configuration's.
    let reg = writing(cx.db(), cfg("animals", "test/db/animals.sqlite3"));
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L228", &role_sym(routed.role()));
    check("L229", &(routed.role() == Role::Writing));
    check("L232", &Some(Handler));
    let config = routed.db_config(&reg);
    check("L234", &config.as_ref().map(|_| Pool));
    check(
        "L235",
        &Hash(config.and_then(|c| c.database).unwrap_or_default()),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_switching_connections_with_database_hash_uses_passed_role_and_database(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = writing(cx.db(), cfg("primary", "test/db/primary.sqlite3"));
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L254", &role_sym(routed.role()));
    check("L255", &(routed.role() == Role::Writing));
    check("L258", &Some(Handler));
    let config = routed.db_config(&reg);
    check("L260", &config.as_ref().map(|_| Pool));
    check(
        "L261",
        &Hash(config.and_then(|c| c.database).unwrap_or_default()),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_connects_to_with_single_configuration(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = writing(cx.db(), cfg("development", "test/db/primary.sqlite3"));
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L276", &Some(Handler));
    check("L277", &role_sym(routed.role()));
    check("L278", &(routed.role() == Role::Writing));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_connects_to_using_top_level_key_in_two_level_config(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    // `connects_to database: { writing: :development, reading: :development_readonly }`
    let reg = writing(cx.db(), cfg("development", "test/db/primary.sqlite3")).with_config(
        BASE,
        ShardKey::DEFAULT,
        Role::Reading,
        cfg("development_readonly", "test/db/readonly.sqlite3"),
    );
    let reading = reg
        .route(BASE, &Scope::new().role(Role::Reading))
        .unwrap()
        .db_config(&reg);
    check("L293", &reading.as_ref().map(|_| Pool));
    check("L294", &reading.and_then(|c| c.database));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_connects_to_returns_array_of_established_connections(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = writing(cx.db(), cfg("development", "test/db/primary.sqlite3")).with_config(
        BASE,
        ShardKey::DEFAULT,
        Role::Reading,
        cfg("development_readonly", "test/db/readonly.sqlite3"),
    );
    // `assert_equal [retrieve_connection_pool(.., :writing), retrieve_connection_pool(.., :reading)], result`: the pools
    // `connects_to` established, writing first.
    let ids: Vec<Option<u64>> = [Role::Writing, Role::Reading]
        .map(|role| {
            reg.route(BASE, &Scope::new().role(role))
                .ok()
                .map(|r| r.pool_id())
        })
        .into();
    loco_orm_conformance::oracle::check_held(
        "L309",
        &["assert_equal"],
        ids.iter().all(Option::is_some),
    );
}

// ---- sharding ----------------------------------------------------------------------------------

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_establishing_a_connection_in_connected_to_block_uses_current_role_and_shard(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let one = ShardKey("shard_one");
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, cx.db().clone())
        .connect(BASE, one, cx.db().clone());
    // `connected_to(role: :writing, shard: :shard_one) { Person.first }`
    let routed = reg
        .route(
            BASE,
            &Scope::new().on(&[BASE]).connected_to(Role::Writing, one),
        )
        .unwrap();
    let first = raw::select_all("SELECT * FROM people LIMIT 1")
        .run()
        .on(&routed)
        .await;
    check_holds("L22", first.is_ok());
    let mut shards: Vec<&str> = reg.shards(BASE).iter().map(|s| s.0).collect();
    shards.sort_unstable();
    let names: Vec<Sym> = shards.into_iter().map(Sym::new).collect();
    check("L24", &names);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_retrieves_proper_connection_with_nested_connected_to(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let one = ShardKey("shard_one");
    let mut reg = Registry::new();
    for (shard, writer, reader, db) in [
        (
            ShardKey::DEFAULT,
            "primary",
            "primary_replica",
            "test/db/primary.sqlite3",
        ),
        (
            one,
            "primary_shard_one",
            "primary_shard_one_replica",
            "test/db/primary_shard_one.sqlite3",
        ),
    ] {
        reg = reg
            .connect(BASE, shard, cx.db().clone())
            .with_config(BASE, shard, Role::Writing, cfg(writer, db))
            .with_config(BASE, shard, Role::Reading, cfg(reader, db));
    }
    let name = |scope: &Scope| {
        reg.route(BASE, scope)
            .unwrap()
            .db_config(&reg)
            .map(|c| c.name)
    };
    let outer = Scope::new().on(&[BASE]).connected_to(Role::Reading, one);
    check("L248", &name(&outer));
    // The shard in use stays when only the role changes.
    check("L252", &name(&outer.on(&[BASE]).role(Role::Writing)));
    // The shard can be overridden as well.
    check(
        "L257",
        &name(
            &outer
                .on(&[BASE])
                .connected_to(Role::Reading, ShardKey::DEFAULT),
        ),
    );
    // The outer scope is untouched.
    check("L261", &name(&outer));
}

/// A row of `shard_connection_test_models`, stored in the database of one shard.
async fn put(executor: &loco_orm::Routed, table: &str, key: &str) {
    raw::execute(&format!("INSERT INTO {table} (shard_key) VALUES ('{key}')"))
        .run()
        .on(executor)
        .await
        .unwrap();
}

async fn find(executor: &loco_orm::Routed, table: &str, key: &str) -> Option<String> {
    let rows = raw::select_all(&format!(
        "SELECT shard_key FROM {table} WHERE shard_key = '{key}'"
    ))
    .run()
    .on(executor)
    .await
    .unwrap();
    rows.rows().first().and_then(|r| match &r[0] {
        raw::Cast::Text(t) => Some(t.clone()),
        _ => None,
    })
}

async fn memory() -> loco_orm::Db {
    loco_orm::Db::connect("sqlite::memory:").await.unwrap()
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_same_shards_across_clusters() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (secondary, other) = (Base("SecondaryBase"), Base("SomeOtherBase"));
    let one = ShardKey("one");
    let reg = Registry::new()
        .connect(secondary, one, memory().await)
        .connect(other, one, memory().await);
    let scope = Scope::new()
        .on(&[secondary, other])
        .connected_to(Role::Writing, one);
    let (a, b) = (
        reg.route(secondary, &scope).unwrap(),
        reg.route(other, &scope).unwrap(),
    );
    raw::execute("CREATE TABLE shard_connection_test_models (shard_key VARCHAR (255))")
        .run()
        .on(&a)
        .await
        .unwrap();
    put(&a, "shard_connection_test_models", "test_model_default").await;
    raw::execute("CREATE TABLE shard_connection_test_model_bs (shard_key VARCHAR (255))")
        .run()
        .on(&b)
        .await
        .unwrap();
    put(&b, "shard_connection_test_model_bs", "test_model_b_default").await;
    check(
        "L433",
        &find(&a, "shard_connection_test_models", "test_model_default").await,
    );
    check(
        "L434",
        &find(&b, "shard_connection_test_model_bs", "test_model_b_default").await,
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_sharding_separation() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let one = ShardKey("one");
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, memory().await)
        .connect(BASE, one, memory().await);
    let at = |shard| {
        reg.route(
            BASE,
            &Scope::new().on(&[BASE]).connected_to(Role::Writing, shard),
        )
        .unwrap()
    };
    let (default, other) = (at(ShardKey::DEFAULT), at(one));
    for shard in [&default, &other] {
        raw::execute("CREATE TABLE shard_connection_test_models (shard_key VARCHAR (255))")
            .run()
            .on(shard)
            .await
            .unwrap();
    }
    let table = "shard_connection_test_models";
    // A record created on the default shard.
    put(&default, table, "foo").await;
    check_held(
        "L455",
        &["assert"],
        find(&default, table, "foo").await.is_some(),
    );
    // The other shard cannot see it, and takes a record of its own.
    check_held(
        "L461",
        &["refute"],
        find(&other, table, "foo").await.is_none(),
    );
    put(&other, table, "bar").await;
    // The default shard has not got the other's record, and still has its own.
    check_held(
        "L467",
        &["refute"],
        find(&default, table, "bar").await.is_none(),
    );
    check_held(
        "L468",
        &["assert"],
        find(&default, table, "foo").await.is_some(),
    );
}

// ---- named role / default shard (XJ's `Role::Named`, `Registry::default_shard`) -------------------

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_loading_relations_with_multi_db_connections(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `connects_to database: { writing: :memory:, secondary: :memory: }`: the `secondary` role has a database of its own.
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, memory().await)
        .connect_named(BASE, ShardKey::DEFAULT, "secondary", memory().await);
    let secondary = reg
        .route(BASE, &Scope::new().role(Role::Named("secondary")))
        .unwrap();
    raw::execute("CREATE TABLE `multi_connection_test_models` (connection_role VARCHAR (255))")
        .run()
        .on(&secondary)
        .await
        .unwrap();
    raw::execute("INSERT INTO multi_connection_test_models (connection_role) VALUES ('reading')")
        .run()
        .on(&secondary)
        .await
        .unwrap();
    // The relation is built inside the block and loaded after it: it keeps the secondary connection.
    let rows = raw::select_all(
        "SELECT connection_role FROM multi_connection_test_models WHERE connection_role = 'reading' LIMIT 1",
    )
    .run().on(&secondary)
    .await
    .unwrap();
    let first = rows.rows().first().and_then(|r| match &r[0] {
        raw::Cast::Text(t) => Some(t.clone()),
        _ => None,
    });
    check("L86", &first);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_default_shard_is_chosen_by_first_key_or_default(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (secondary, other) = (Base("SecondaryBase"), Base("SomeOtherBase"));
    // `SecondaryBase.connects_to shards: { not_default: .. }`, `SomeOtherBase.connects_to database: { writing: .. }`.
    let reg = Registry::new()
        .connect(secondary, ShardKey("not_default"), memory().await)
        .connect(other, ShardKey::DEFAULT, memory().await);
    check("L418", &Sym::new(reg.default_shard(secondary).0));
    check("L419", &Sym::new(reg.default_shard(other).0));
}
