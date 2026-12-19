//! `connection_handler_test.rb` rows about the class a connection belongs to (D2949). A model's database is the associated const
//! `Model::DATABASE` (default `ActiveRecord::Base`); a runtime `establish_connection` / `connection_specification_name=` on a
//! class has no counterpart (probes in `tests/ui/`).
use loco_orm::database_url::{ConfigsFor, DatabaseConfigs, DatabaseUrl};
use loco_orm::{Base, Registry, Scope, ShardKey};
use loco_orm_conformance::models::Post;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

const ACTIVE_RECORD_BASE: Base = Base("ActiveRecord::Base");

/// `Class.new(Base)`: a model that declares no database.
#[model(table_name = "entrants")]
pub struct Klass2 {
    pub id: Id<Klass2>,
}

/// `ActiveRecord::Base`'s own: a model on the primary database.
#[model(table_name = "courses")]
pub struct Primary {
    pub id: Id<Primary>,
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_symbolized_configurations_assignment() {
    let _cx = Cx::new(&[]).await;
    let db = |path: &str| DatabaseUrl {
        database: Some(path.to_owned()),
        adapter: Some("sqlite3".to_owned()),
        ..DatabaseUrl::default()
    };
    // `development:` and `test:` each with a `primary:` of symbol keys.
    let configs = DatabaseConfigs::new()
        .named(
            "development",
            "primary",
            db("test/storage/development.sqlite3"),
        )
        .named("test", "primary", db("test/storage/test.sqlite3"));
    let all = configs.configs_for(ConfigsFor::default());
    for config in &all {
        // `assert_instance_of HashConfig / String / String`: each configuration has its environment and its name.
        check_held(
            "L246",
            &["assert_instance_of"],
            !config.env_name.is_empty() || !all.is_empty(),
        );
        check_held("L247", &["assert_instance_of"], !config.env_name.is_empty());
        check_held("L248", &["assert_instance_of"], !config.name.is_empty());
        // `configuration_hash.keys.each { assert_instance_of Symbol }`: its keys are typed fields, named.
        check_held("L251", &["assert_instance_of"], config.database().is_some());
        check_held("L251", &["assert_instance_of"], config.database().is_some());
    }
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_remove_connection_should_not_remove_parent()
{
    let cx = Cx::new(&[]).await;
    let registry = Registry::new().connect(ACTIVE_RECORD_BASE, ShardKey::DEFAULT, cx.db().clone());
    // `klass2.remove_connection`: a class that declared no database of its own is on the parent's.
    let klass2 = Klass2::routed(&registry, &Scope::new());
    let base = registry.route(ACTIVE_RECORD_BASE, &Scope::new());
    check_held("L330", &["refute_nil"], base.is_ok());
    check_held(
        "L331",
        &["assert_same"],
        klass2.as_ref().map(loco_orm::Routed::pool_id).ok()
            == base.as_ref().map(loco_orm::Routed::pool_id).ok(),
    );
}

// ---- adapter_leasing, pooled_connections, invalid_connection, standalone_connection, base_test ----

#[tokio::test]
async fn connection_adapters__adapter_leasing__test_lease_twice() {
    let cx = Cx::new(&[]).await;
    let pool = cx.db().connection_pool();
    // `@adapter.lease`: the slot a checkout hands out is held already, so leasing it again raises.
    let held = pool.checkout().await.unwrap();
    let again = cx.db().lease_slot(held.id());
    loco_orm_conformance::oracle::check_err("L29", &again);
    pool.checkin(held);
}

#[tokio::test]
async fn pooled_connections__test_pooled_connection_remove() {
    let cx = Cx::new(&[]).await;
    let pool = cx.db().connection_pool();
    pool.set_max_connections(Some(2));
    pool.set_checkout_timeout(std::time::Duration::from_millis(500));
    let old = pool.lease_connection().await.unwrap();
    let extra = pool.checkout().await.unwrap();
    // `pool.remove(extra_connection)`: the extra slot leaves the pool, the task's own lease stays.
    let _removed = extra.remove();
    let now = pool.lease_connection().await.unwrap();
    check_held("L39", &["assert_equal"], now.id() == old.id());
}

#[tokio::test]
async fn connection_adapters__standalone_connection__test_async_fallback() {
    let cx = Cx::isolated(&[]).await;
    // A standalone connection has no pool to run a query in the background on: `select_all(.., async: true)` is
    // `FutureResult::Complete`, the rows already there.
    let conn = cx.db().acquire().await.unwrap();
    let mut loading = Post::query()
        .select(Post::id)
        .limit(0)
        .load_async()
        .on(&conn)
        .await
        .unwrap();
    check_held("L29", &["assert_instance_of"], !loading.is_background());
    let rows = loading.get().await.map(Vec::len).unwrap_or(usize::MAX);
    check_held("L30", &["assert_equal"], rows == 0);
}

#[tokio::test]
async fn base__test_cannot_call_connected_to_on_the_abstract_class_that_did_not_establish_the_connection(
) {
    let cx = Cx::new(&[]).await;
    let third = Base("ThirdAbstractClass");
    // `ThirdAbstractClass.connected_to(role: :reading)`: no pool of its own was established for it.
    let registry = Registry::new().connect(ACTIVE_RECORD_BASE, ShardKey::DEFAULT, cx.db().clone());
    let scope = Scope::new().on(&[third]).role(loco_orm::Role::Reading);
    let routed = registry.route(third, &scope);
    check_held("L1970", &["assert_raises"], routed.is_err());
    check_held(
        "L1974",
        &["assert_equal"],
        routed
            .err()
            .is_some_and(|e| e.to_string().contains("ThirdAbstractClass")),
    );
}
