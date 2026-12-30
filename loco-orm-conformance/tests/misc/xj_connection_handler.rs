//! `connection_handler_test.rb` rows about the class a connection belongs to (D2949). A model's database is the associated const
//! `Model::DATABASE` (default `ActiveRecord::Base`); which pool that name stands for is the `Registry`'s to say, so a runtime
//! `establish_connection` on a class is a `Registry::connect` under the model's name (D6475).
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
async fn connection_adapters__connection_handler__test_remove_connection_should_not_remove_parent()
{
    let cx = Cx::new(&[]).await;
    let registry = Registry::new().connect(ACTIVE_RECORD_BASE, ShardKey::DEFAULT, cx.db().clone());
    // `klass2.remove_connection`: a class that declared no database of its own is on the parent's, and has no pool to remove.
    let registry = registry.remove_connection_pool(Base("Klass2"), ShardKey::DEFAULT);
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

/// `Class.new(Base)` named `"klass2"`, which gets a pool of its own later: it declares its name.
#[model(table_name = "entrants", database = "klass2")]
pub struct NamedKlass2 {
    pub id: Id<NamedKlass2>,
}

#[tokio::test]
async fn connection_adapters__connection_handler__test_a_class_using_custom_pool_and_switching_back_to_primary(
) {
    const KLASS2: Base = Base("klass2");
    let cx = Cx::with_second(&[]).await;
    let pool_of = |registry: &Registry, base: Base| {
        let routed = registry.route(base, &Scope::new());
        routed.expect("the database is registered").pool_id()
    };
    let klass2 = |registry: &Registry| {
        let routed = NamedKlass2::routed(registry, &Scope::new());
        routed
            .expect("the model's database is registered")
            .pool_id()
    };
    // A name that is not registered is an error, not the parent's pool: until it has one of its own, `klass2` is
    // registered with the primary's.
    let registry = Registry::new()
        .connect(ACTIVE_RECORD_BASE, ShardKey::DEFAULT, cx.db().clone())
        .connect(KLASS2, ShardKey::DEFAULT, cx.db().clone());
    let base = pool_of(&registry, ACTIVE_RECORD_BASE);
    check_held("L285", &["assert_same"], klass2(&registry) == base);
    // `pool = klass2.establish_connection(..)`
    let registry = registry.connect(KLASS2, ShardKey::DEFAULT, cx.db2().clone());
    let pool = pool_of(&registry, KLASS2);
    let base = pool_of(&registry, ACTIVE_RECORD_BASE);
    check_held("L288", &["assert_same"], klass2(&registry) == pool);
    check_held("L289", &["refute_same"], klass2(&registry) != base);
    // `klass2.remove_connection`: the primary's pool again.
    let registry = registry.connect(KLASS2, ShardKey::DEFAULT, cx.db().clone());
    let base = pool_of(&registry, ACTIVE_RECORD_BASE);
    check_held("L293", &["assert_same"], klass2(&registry) == base);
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
    let cx = Cx::isolated(&["posts"]).await;
    // A standalone connection has no pool to run a query in the background on: `select_all(.., async: true)` is
    // `FutureResult::Complete`, the rows already there. Every connection here comes from a pool, so this is one taken
    // out of it: a statement on it runs there and then as well.
    let conn = cx.db().acquire().await.unwrap();
    let mut loading = loco_orm::raw::query::<(i64,)>("SELECT 1")
        .load_async()
        .on(&conn)
        .await
        .unwrap();
    check_held("L29", &["assert_instance_of"], !loading.is_background());
    let rows: Vec<_> = loading
        .get()
        .await
        .unwrap()
        .iter()
        .map(|(one,)| vec![*one])
        .collect();
    check("L30", &rows);
}
