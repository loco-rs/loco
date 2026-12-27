//! `fixtures_test.rb` `MultipleFixtureConnectionsTest` (D2932): a base whose shard has a writing role only has no reading
//! connection to retrieve. A shard registered with `connect_writing_only` is Rails' `two: { writing: :default }`.
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_err, check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

const BASE: Base = Base("ActiveRecord::Base");

#[tokio::test]
async fn fixtures__test_only_existing_connections_are_replaced() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["dogs"]).await;
    let reg = Registry::new()
        .connect(BASE, ShardKey::DEFAULT, cx.db().clone())
        .connect_writing_only(BASE, ShardKey("two"), cx.db().clone());
    reg.setup_shared_connection_pool().unwrap();
    let scope = Scope::new().connected_to(Role::Reading, ShardKey("two"));
    check_err("L1747", &reg.route(BASE, &scope).map(|_| ()));
}

#[tokio::test]
async fn fixtures__test_only_existing_connections_are_restored() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["dogs"]).await;
    // After the shared pools are torn down only the writing connection is left: here a registry that never had another.
    let reg = Registry::new().connect_writing_only(BASE, ShardKey::DEFAULT, cx.db().clone());
    let scope = Scope::new().role(Role::Reading);
    check_err("L1758", &reg.route(BASE, &scope).map(|_| ()));
}

/// A `Db` whose reading role has a pool of its own (Rails' `readonly` config, no shared fixture pool).
async fn with_own_replica(cx: &Cx) -> loco_orm::Db {
    let url = std::env::var("ORM_PG_URL").ok();
    let _ = cx;
    if let Some(url) = url {
        loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(&url).replica_url(&url))
            .await
            .unwrap()
    } else {
        let path = std::env::temp_dir().join(format!("loco_orm_ro_{}.db", std::process::id()));
        let url = format!("sqlite://{}?mode=rwc", path.display());
        loco_orm::Db::connect_with(loco_orm::ConnectOptions::new(&url).replica_url(&url))
            .await
            .unwrap()
    }
}

/// Rails compares the writing and the reading connection of `shard`: the same under shared fixtures, different once the shared
/// pool is torn down. Here the connection is identified by its pool.
async fn same_then_different(shard: ShardKey, keys: [&str; 2]) {
    let cx = Cx::new(&["dogs"]).await;
    // Rails' fixtures put the writing pool in the place of the others (`setup_shared_connection_pool`) and take it out
    // again. A `Registry` is a value and is never changed under a test: the shared one and the one with a reading
    // pool of its own are two, and going back from the first to the second is not checked.
    let shared = Registry::new().connect(BASE, shard, cx.db().clone());
    let pool = |reg: &Registry, role| {
        reg.route(BASE, &Scope::new().connected_to(role, shard))
            .unwrap()
            .pool_id()
    };
    let same = pool(&shared, Role::Writing) == pool(&shared, Role::Reading);
    check_held(keys[0], &["assert_equal"], same);
    let own = Registry::new().connect(BASE, shard, with_own_replica(&cx).await);
    let different = pool(&own, Role::Writing) != pool(&own, Role::Reading);
    check_held(keys[1], &["refute_equal"], different);
}

#[tokio::test]
async fn fixtures__test_writing_and_reading_connections_are_the_same() {
    if rails_skipped() {
        return;
    }
    same_then_different(ShardKey::DEFAULT, ["L1709", "L1716"]).await;
}

#[tokio::test]
async fn fixtures__test_writing_and_reading_connections_are_the_same_for_non_default_shards() {
    if rails_skipped() {
        return;
    }
    same_then_different(ShardKey("two"), ["L1729", "L1736"]).await;
}

#[tokio::test]
async fn fixtures__test_uses_writing_connection_for_fixtures() {
    if rails_skipped() {
        return;
    }
    use loco_orm_conformance::schema::d::Dog;
    let cx = Cx::new(&["dogs"]).await;
    // `connects_to database: { writing: :default, reading: :readonly }` under the fixtures' shared pool: reading shares the writing connection.
    let reg = Registry::new().connect(BASE, ShardKey::DEFAULT, cx.db().clone());
    let reading = reg.route(BASE, &Scope::new().role(Role::Reading)).unwrap();
    Dog::query().first().on(&reading).await.unwrap();
    // `connected_to(role: :writing) { Dog.create! alias: "Doggo" }` inside the reading block.
    let writing = reg.route(BASE, &Scope::new().role(Role::Writing)).unwrap();
    let dog = Dog::new()
        .set(Dog::alias, Some("Doggo".to_owned()))
        .create()
        .on(&writing)
        .await
        .unwrap();
    check("L1698", &dog);
}
