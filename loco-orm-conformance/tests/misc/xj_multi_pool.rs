//! `connection_handlers_multi_pool_config_test.rb` (D2949): one base registered on two shards, each shard its own pool.
//! `Registry::retrieve_connection_pool`, `remove_connection_pool` and `connected` are the handler's.
use loco_orm::{Base, ConnectOptions, Registry, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_held, rails_skipped, Dialect};
use loco_orm_conformance::prelude::*;

const PRIMARY: Base = Base("primary");
const TWO: ShardKey = ShardKey("pool_config_two");

/// `establish_connection(:primary)`: a pool that holds no connection until it is asked for one.
async fn lazy(cx: &Cx, tag: &str) -> Db {
    let url = match cx.dialect() {
        Dialect::Sqlite => {
            let path = std::env::temp_dir()
                .join(format!("loco_orm_pool_cfg_{tag}_{}.db", std::process::id()));
            let _ = std::fs::remove_file(&path);
            format!("sqlite://{}?mode=rwc", path.display())
        }
        Dialect::Postgres => std::env::var("ORM_PG_URL").expect("ORM_PG_URL"),
    };
    Db::connect_with(ConnectOptions::new(url).lazy_pool(true))
        .await
        .unwrap()
}

async fn two_shards(cx: &Cx) -> Registry {
    Registry::new()
        .connect(PRIMARY, ShardKey::DEFAULT, lazy(cx, "a").await)
        .connect(PRIMARY, TWO, lazy(cx, "b").await)
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_pool_config__test_establish_connection_with_pool_configs(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = two_shards(&cx).await;
    let default_pool = reg.retrieve_connection_pool(PRIMARY, ShardKey::DEFAULT);
    let other_pool = reg.retrieve_connection_pool(PRIMARY, TWO);
    check_held("L39", &["refute_nil"], default_pool.is_some());
    // Each pool by the role and shard that route to it.
    let pool = |db: Option<&Db>| {
        let id = db.unwrap().pool_id(loco_orm::Role::Writing);
        [ShardKey::DEFAULT, TWO]
            .map(|shard| reg.route(PRIMARY, &Scope::new().shard(shard)).unwrap())
            .iter()
            .find(|routed| routed.pool_id() == id)
            .map(|routed| loco_orm_conformance::ser::pool(routed))
    };
    check("L40", &pool(other_pool));
    // `:default` if passed with no key.
    let unnamed = reg.retrieve_connection_pool(PRIMARY, reg.default_shard(PRIMARY));
    check("L43", &pool(unnamed));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_pool_config__test_remove_connection() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = two_shards(&cx)
        .await
        .remove_connection_pool(PRIMARY, ShardKey::DEFAULT);
    check_held(
        "L66",
        &["assert_nil"],
        reg.retrieve_connection_pool(PRIMARY, ShardKey::DEFAULT)
            .is_none(),
    );
    check_held(
        "L67",
        &["refute_nil"],
        reg.retrieve_connection_pool(PRIMARY, TWO).is_some(),
    );
}

#[tokio::test]
async fn connection_adapters__connection_handlers_multi_pool_config__test_connected() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = two_shards(&cx).await;
    // `connection_pool_list(:writing).first.checkout.connect!`: the default shard's pool connects.
    let first = reg
        .retrieve_connection_pool(PRIMARY, ShardKey::DEFAULT)
        .unwrap();
    let mut conn = first.connection_pool().checkout().await.unwrap();
    conn.connect().await.unwrap();
    first.connection_pool().checkin(conn);
    check_held(
        "L90",
        &["assert"],
        reg.connected(PRIMARY, ShardKey::DEFAULT),
    );
    check_held(
        "L91",
        &["assert"],
        reg.connected(PRIMARY, reg.default_shard(PRIMARY)),
    );
    check_held("L92", &["refute"], !reg.connected(PRIMARY, TWO));
}
