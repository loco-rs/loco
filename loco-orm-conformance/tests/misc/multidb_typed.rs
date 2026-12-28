//! `connection_handlers_multi_db_test.rb` and `connection_handlers_sharding_db_test.rb`, the `deferred(multidb-typed)` rows
//! that use the writing and the reading role (unit XN, D3306). `connects_to database: { writing:, reading: }` and
//! `shards: { .. }` are a `Registry` with a `Db` per shard (and a configuration per role, `with_config`); a `connected_to`
//! block is a `Scope`; `connection_pool.db_config` is `Routed::db_config`. A `ConnectionPool` and a `ConnectionHandler` are
//! Ruby objects the recorder keeps as opaque; the database names, the shard order and the rows read back are checked
//! against the trace.
use loco_orm::database_url::{DatabaseConfigs, DatabaseUrl};
use loco_orm::raw;
use loco_orm::{Base, ConnectOptions, Registry, Role, RoleConfig, Scope, ShardKey};
use loco_orm_conformance::ar::Person;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_holds, check_passes, rails_skipped, unchecked};
use loco_orm_conformance::prelude::*;

const BASE: Base = Base("ActiveRecord::Base");

fn cfg(name: &str, database: &str) -> RoleConfig {
    RoleConfig {
        name: name.to_owned(),
        database: Some(database.to_owned()),
    }
}

/// The role's symbol (`:writing`).
fn role_sym(role: Role) -> Sym {
    Sym::new(match role {
        Role::Writing => "writing",
        Role::Reading => "reading",
        Role::Named(name) => name,
    })
}

/// `{ adapter: "sqlite3", database: database }`.
pub fn sqlite(database: &str) -> DatabaseUrl {
    DatabaseUrl {
        dialect: Some(loco_orm::Dialect::Sqlite),
        database: Some(database.to_owned()),
        ..DatabaseUrl::default()
    }
}

/// `ActiveRecord::Base.connects_to database: { writing: .., reading: .. }`: a pool open on the file each configuration
/// names, below a directory of the test's own, and the configuration each role was opened from.
pub async fn connects_to(
    tag: &str,
    configs: &DatabaseConfigs,
    writing: &str,
    reading: Option<&str>,
) -> Registry {
    let root = std::env::temp_dir().join(format!("loco_orm_{tag}_{}", std::process::id()));
    let config = |name: &str| configs.find_db_config(name, "default_env").unwrap();
    let url = |name: &str| {
        let path = root.join(config(name).database().unwrap());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        format!("sqlite://{}?mode=rwc", path.display())
    };
    let mut options = ConnectOptions::new(url(writing));
    if let Some(reading) = reading {
        options = options.replica_url(url(reading));
    }
    let db = loco_orm::Db::connect_with(options).await.unwrap();
    let mut registry = Registry::new().connect(BASE, ShardKey::DEFAULT, db);
    for (role, name) in [(Role::Writing, Some(writing)), (Role::Reading, reading)] {
        if let Some(name) = name {
            let from = cfg(&config(name).name, config(name).database().unwrap());
            registry = registry.with_config(BASE, ShardKey::DEFAULT, role, from);
        }
    }
    registry
}

/// The database file a pool is open on, from `test/` on.
async fn open_file(pool: &loco_orm::Routed) -> Option<String> {
    let (_, _, file) = raw::query::<(i64, String, String)>("PRAGMA database_list")
        .one()
        .on(pool)
        .await
        .unwrap();
    file.find("test/db/").map(|at| file[at..].to_owned())
}

/// `pool.db_config.configuration_hash` of the pool a role routes to: its adapter, and the database its configuration
/// names, which must be the one it is open on.
pub async fn configuration_hash(reg: &Registry, pool: &loco_orm::Routed) -> serde_json::Value {
    let named = pool.db_config(reg).and_then(|c| c.database);
    let open = open_file(pool).await;
    let adapter = match pool.db().dialect() {
        loco_orm::Dialect::Sqlite => "sqlite3",
        _ => "postgresql",
    };
    serde_json::json!({ ":adapter": adapter, ":database": open.filter(|o| Some(o) == named.as_ref()) })
}

/// Why `assert_equal handler, ActiveRecord::Base.connection_handler` is not asked.
const ONE_HANDLER: &str =
    "the handler is the `Registry` value the test holds: there is no other to compare it with";

/// `"animals"` and `"primary"` of `"default_env"`.
fn animals_and_primary() -> DatabaseConfigs {
    DatabaseConfigs::new()
        .named("default_env", "animals", sqlite("test/db/animals.sqlite3"))
        .named("default_env", "primary", sqlite("test/db/primary.sqlite3"))
}

/// `"development"` and `"development_readonly"`, each an environment with one configuration.
fn development() -> DatabaseConfigs {
    DatabaseConfigs::new()
        .env("development", sqlite("test/db/primary.sqlite3"))
        .env("development_readonly", sqlite("test/db/readonly.sqlite3"))
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_switching_connections_with_database_symbol_uses_default_role(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let reg = connects_to("symbol", &animals_and_primary(), "animals", None).await;
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L228", &role_sym(routed.role()));
    check("L229", &(routed.role() == Role::Writing));
    unchecked("L232", &["assert_equal"], ONE_HANDLER);
    check_passes(
        "L234",
        reg.retrieve_connection_pool(BASE, ShardKey::DEFAULT)
            .is_some(),
    );
    check("L235", &configuration_hash(&reg, &routed).await);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_switching_connections_with_database_hash_uses_passed_role_and_database(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let reg = connects_to("hash", &animals_and_primary(), "primary", None).await;
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    check("L254", &role_sym(routed.role()));
    check("L255", &(routed.role() == Role::Writing));
    unchecked("L258", &["assert_equal"], ONE_HANDLER);
    check_passes(
        "L260",
        reg.retrieve_connection_pool(BASE, ShardKey::DEFAULT)
            .is_some(),
    );
    check("L261", &configuration_hash(&reg, &routed).await);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_connects_to_with_single_configuration(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let reg = connects_to("single", &development(), "development", None).await;
    let routed = reg.route(BASE, &Scope::new()).unwrap();
    unchecked("L276", &["assert_equal"], ONE_HANDLER);
    check("L277", &role_sym(routed.role()));
    check("L278", &(routed.role() == Role::Writing));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_connects_to_using_top_level_key_in_two_level_config(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let reg = connects_to(
        "toplevel",
        &development(),
        "development",
        Some("development_readonly"),
    )
    .await;
    let reading = reg.route(BASE, &Scope::new().role(Role::Reading));
    check_passes("L293", reading.is_ok());
    let reading = reading.unwrap();
    let named = reading.db_config(&reg).and_then(|c| c.database);
    // The pool is open on the database its configuration names.
    check(
        "L294",
        &open_file(&reading)
            .await
            .filter(|open| Some(open) == named.as_ref()),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_connects_to_returns_array_of_established_connections(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let reg = connects_to(
        "array",
        &development(),
        "development",
        Some("development_readonly"),
    )
    .await;
    // The pools `connects_to` established, writing first, are those the roles route to.
    let (mut pools, mut routed_ids) = (Vec::new(), Vec::new());
    for role in [Role::Writing, Role::Reading] {
        let routed = reg.route(BASE, &Scope::new().role(role)).unwrap();
        let mut pool = loco_orm_conformance::ser::pool(&routed);
        pool["database"] = open_file(&routed).await.into();
        pools.push(pool);
        routed_ids.push(routed.pool_id());
    }
    check("L309", &pools);
    let established = reg.pool_ids(None);
    check_held(
        "L309#0",
        &["assert_equal"],
        established == routed_ids && established.len() == 2,
    );
}

// ---- sharding ----------------------------------------------------------------------------------

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_establishing_a_connection_in_connected_to_block_uses_current_role_and_shard(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(&["people"]).await;
    let one = ShardKey("shard_one");
    let reg = Registry::new().connect(BASE, ShardKey::DEFAULT, cx.db().clone());
    // `connected_to(role: :writing, shard: :shard_one) { establish_connection(db_config); Person.first }`. A `Scope` is not
    // ambient: `connect` is told its shard. So that it takes the block's is not checked, only that the block finds it.
    let block = Scope::new().role(Role::Writing).shard(one);
    let reg = reg.connect(BASE, one, cx.db().clone());
    let routed = reg.route(BASE, &block).unwrap();
    let first = Person::first().on(&routed).await;
    check_holds("L22", matches!(first, Ok(Some(_))));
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
    let outer = Scope::new().connected_to(Role::Reading, one);
    check("L248", &name(&outer));
    // The shard in use stays when only the role changes.
    check("L252", &name(&outer.role(Role::Writing)));
    // The shard can be overridden as well.
    check(
        "L257",
        &name(&outer.connected_to(Role::Reading, ShardKey::DEFAULT)),
    );
    // The outer scope is untouched.
    check("L261", &name(&outer));
}

/// `ShardConnectionTestModel < SecondaryBase`.
#[model(table_name = "shard_connection_test_models", primary_key = none)]
struct ShardConnectionTestModel {
    shard_key: Option<String>,
}
loco_orm_conformance::ser_model!(ShardConnectionTestModel);

/// `ShardConnectionTestModelB < SomeOtherBase`.
#[model(table_name = "shard_connection_test_model_bs", primary_key = none)]
struct ShardConnectionTestModelB {
    shard_key: Option<String>,
}

const SECONDARY: Base = Base("SecondaryBase");
const SOME_OTHER: Base = Base("SomeOtherBase");

async fn execute(on: &loco_orm::Routed, sql: &str) {
    raw::execute(sql).run().on(on).await.unwrap();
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
    let one = ShardKey("one");
    let reg = Registry::new()
        .connect(SECONDARY, one, memory().await)
        .connect(SOME_OTHER, one, memory().await);
    // `ActiveRecord::Base.connected_to(role: :writing, shard: :one)` swaps every base.
    let block = Scope::new().role(Role::Writing).shard(one);
    let a = reg.route(SECONDARY, &block).unwrap();
    let b = reg.route(SOME_OTHER, &block).unwrap();
    execute(
        &a,
        "CREATE TABLE `shard_connection_test_models` (shard_key VARCHAR (255))",
    )
    .await;
    ShardConnectionTestModel::new()
        .set(ShardConnectionTestModel::shard_key, "test_model_default")
        .create()
        .on(&a)
        .await
        .unwrap();
    execute(
        &b,
        "CREATE TABLE `shard_connection_test_model_bs` (shard_key VARCHAR (255))",
    )
    .await;
    ShardConnectionTestModelB::new()
        .set(ShardConnectionTestModelB::shard_key, "test_model_b_default")
        .create()
        .on(&b)
        .await
        .unwrap();
    let taken = ShardConnectionTestModel::filter(
        ShardConnectionTestModel::shard_key.eq("test_model_default"),
    )
    .limit(1)
    .all()
    .on(&a)
    .await
    .unwrap();
    check("L433", &taken.first().and_then(|m| m.shard_key.clone()));
    let taken = ShardConnectionTestModelB::filter(
        ShardConnectionTestModelB::shard_key.eq("test_model_b_default"),
    )
    .limit(1)
    .all()
    .on(&b)
    .await
    .unwrap();
    check("L434", &taken.first().and_then(|m| m.shard_key.clone()));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_sharding_separation() {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let one = ShardKey("one");
    let reg = Registry::new()
        .connect(SECONDARY, ShardKey::DEFAULT, memory().await)
        .connect(SECONDARY, one, memory().await);
    // `ActiveRecord::Base.connected_to(role: :writing, shard: ..)`, and no block at all.
    let at = |shard| {
        reg.route(SECONDARY, &Scope::new().role(Role::Writing).shard(shard))
            .unwrap()
    };
    let (default, other) = (at(ShardKey::DEFAULT), at(one));
    let outside = reg.route(SECONDARY, &Scope::new()).unwrap();
    for shard in [&default, &other] {
        execute(
            shard,
            "CREATE TABLE `shard_connection_test_models` (shard_key VARCHAR (255))",
        )
        .await;
    }
    let create = async |on: &loco_orm::Routed, key: &str| {
        ShardConnectionTestModel::new()
            .set(ShardConnectionTestModel::shard_key, key)
            .create()
            .on(on)
            .await
            .unwrap();
    };
    let find_by = async |on: &loco_orm::Routed, key: &str| {
        ShardConnectionTestModel::find_by(ShardConnectionTestModel::shard_key.eq(key))
            .on(on)
            .await
    };
    // A record created on the default shard, which a block that names it can read.
    create(&outside, "foo").await;
    check("L455", &find_by(&default, "foo").await);
    // The other shard cannot see it, and takes a record of its own.
    check("L461", &find_by(&other, "foo").await);
    create(&other, "bar").await;
    // The default shard has not got the other's record, and still has its own.
    check("L467", &find_by(&outside, "bar").await);
    check("L468", &find_by(&outside, "foo").await);
}

// ---- named role / default shard (XJ's `Role::Named`, `Registry::default_shard`) -------------------

/// `MultiConnectionTestModel < SecondaryBase`.
#[model(table_name = "multi_connection_test_models", primary_key = none)]
struct MultiConnectionTestModel {
    connection_role: Option<String>,
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_db__test_loading_relations_with_multi_db_connections(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    // `SecondaryBase.connects_to database: { writing: :memory:, secondary: :memory: }`: each role has a database of its own.
    let reg = Registry::new()
        .connect(SECONDARY, ShardKey::DEFAULT, memory().await)
        .connect_named(SECONDARY, ShardKey::DEFAULT, "secondary", memory().await);
    let relation = {
        // `ActiveRecord::Base.connected_to(role: :secondary)`
        let secondary = reg
            .route(SECONDARY, &Scope::new().role(Role::Named("secondary")))
            .unwrap();
        execute(
            &secondary,
            "CREATE TABLE `multi_connection_test_models` (connection_role VARCHAR (255))",
        )
        .await;
        MultiConnectionTestModel::new()
            .set(MultiConnectionTestModel::connection_role, "reading")
            .create()
            .on(&secondary)
            .await
            .unwrap();
        MultiConnectionTestModel::filter(MultiConnectionTestModel::connection_role.eq("reading"))
            .limit(1)
            .all()
            .on(&secondary)
    };
    // Built inside the block and loaded after it: it keeps the secondary connection.
    let rows = relation.await.unwrap();
    check(
        "L86",
        &rows.first().and_then(|row| row.connection_role.clone()),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_default_shard_is_chosen_by_first_key_or_default(
) {
    if rails_skipped() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let (secondary, other) = (SECONDARY, SOME_OTHER);
    // `SecondaryBase.connects_to shards: { not_default: .. }`, `SomeOtherBase.connects_to database: { writing: .. }`.
    let reg = Registry::new()
        .connect(secondary, ShardKey("not_default"), memory().await)
        .connect(other, ShardKey::DEFAULT, memory().await);
    check("L418", &Sym::new(reg.default_shard(secondary).0));
    check("L419", &Sym::new(reg.default_shard(other).0));
}
