//! `connection_handlers_sharding_db_test.rb`, the three `*_in_a_multi_threaded_environment` rows (D2949). A `Scope` is a value
//! each task carries, so a swap in one task cannot reach another; each task routes through the registry under its own scope and
//! reads the row of the database it got. Rails' latches are `tokio::sync::Notify` / oneshot channels.
use loco_orm::raw;
use loco_orm::{Base, ConnectOptions, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;
use std::sync::Arc;
use tokio::sync::Notify;

const SECONDARY_BASE: Base = Base("SecondaryBase");
const OTHER_BASE: Base = Base("SomeOtherBase");
const ONE: ShardKey = ShardKey("one");
const SECONDARY: Role = Role::Named("secondary");

/// A SQLite file database with the `shard_connection_test_models` table holding `value`.
async fn seeded(tag: &str, value: &str) -> Db {
    let path = std::env::temp_dir().join(format!("loco_orm_shard_{tag}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let db = Db::connect_with(ConnectOptions::new(format!(
        "sqlite://{}?mode=rwc",
        path.display()
    )))
    .await
    .unwrap();
    raw::execute("CREATE TABLE `shard_connection_test_models` (shard_key VARCHAR (255))")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(&format!(
        "INSERT INTO `shard_connection_test_models` VALUES ('{value}')"
    ))
    .run()
    .on(&db)
    .await
    .unwrap();
    db
}

/// `Model.lease_connection.select_value("SELECT shard_key from shard_connection_test_models")` for the base under `scope`.
async fn value(reg: &Registry, base: Base, scope: &Scope) -> String {
    let routed = reg.route(base, scope).unwrap();
    raw::query::<(String,)>("SELECT shard_key from shard_connection_test_models")
        .one()
        .on(routed.db())
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_swapping_shards_globally_in_a_multi_threaded_environment(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = Registry::new()
        .connect(
            SECONDARY_BASE,
            ShardKey::DEFAULT,
            seeded("g_default", "shard_key_default").await,
        )
        .connect(SECONDARY_BASE, ONE, seeded("g_one", "shard_key_one").await);
    let default_latch = Arc::new(Notify::new());
    let one_latch = Arc::new(Notify::new());
    let thread = {
        let (reg, default_latch, one_latch) =
            (reg.clone(), default_latch.clone(), one_latch.clone());
        tokio::spawn(async move {
            default_latch.notified().await;
            let seen = value(&reg, SECONDARY_BASE, &Scope::new()).await;
            one_latch.notify_one();
            seen
        })
    };
    let one = Scope::new().role(Role::Writing).shard(ONE);
    default_latch.notify_one();
    check("L502", &value(&reg, SECONDARY_BASE, &one).await);
    one_latch.notified().await;
    check("L496", &thread.await.unwrap());
    drop(cx);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_swapping_shards_and_roles_in_a_multi_threaded_environment(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = Registry::new()
        .connect(
            SECONDARY_BASE,
            ShardKey::DEFAULT,
            seeded("r_default", "shard_key_default").await,
        )
        .connect_named(
            SECONDARY_BASE,
            ShardKey::DEFAULT,
            "secondary",
            seeded("r_default_ro", "shard_key_default_secondary").await,
        )
        .connect(SECONDARY_BASE, ONE, seeded("r_one", "shard_key_one").await)
        .connect_named(
            SECONDARY_BASE,
            ONE,
            "secondary",
            seeded("r_one_ro", "shard_key_one_secondary").await,
        );
    let default_latch = Arc::new(Notify::new());
    let one_latch = Arc::new(Notify::new());
    let thread = {
        let (reg, default_latch, one_latch) =
            (reg.clone(), default_latch.clone(), one_latch.clone());
        tokio::spawn(async move {
            default_latch.notified().await;
            let seen = value(&reg, SECONDARY_BASE, &Scope::new()).await;
            one_latch.notify_one();
            seen
        })
    };
    let scope = Scope::new().role(SECONDARY).shard(ONE);
    default_latch.notify_one();
    check("L552", &value(&reg, SECONDARY_BASE, &scope).await);
    one_latch.notified().await;
    check("L546", &thread.await.unwrap());
    drop(cx);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_swapping_granular_shards_and_roles_in_a_multi_threaded_environment(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = Registry::new()
        .connect(
            SECONDARY_BASE,
            ShardKey::DEFAULT,
            seeded("a_default", "shard_key_default").await,
        )
        .connect_named(
            SECONDARY_BASE,
            ShardKey::DEFAULT,
            "secondary",
            seeded("a_default_ro", "shard_key_default_secondary").await,
        )
        .connect(SECONDARY_BASE, ONE, seeded("a_one", "shard_key_one").await)
        .connect_named(
            SECONDARY_BASE,
            ONE,
            "secondary",
            seeded("a_one_ro", "shard_key_one_secondary").await,
        )
        .connect(
            OTHER_BASE,
            ShardKey::DEFAULT,
            seeded("b_default", "shard_key_default_b").await,
        )
        .connect_named(
            OTHER_BASE,
            ShardKey::DEFAULT,
            "secondary",
            seeded("b_default_ro", "shard_key_default_secondary_b").await,
        )
        .connect(OTHER_BASE, ONE, seeded("b_one", "shard_key_one_b").await)
        .connect_named(
            OTHER_BASE,
            ONE,
            "secondary",
            seeded("b_one_ro", "shard_key_one_secondary_b").await,
        );
    let default_latch = Arc::new(Notify::new());
    let one_latch = Arc::new(Notify::new());
    let thread = {
        let (reg, default_latch, one_latch) =
            (reg.clone(), default_latch.clone(), one_latch.clone());
        tokio::spawn(async move {
            default_latch.notified().await;
            let model = value(&reg, SECONDARY_BASE, &Scope::new()).await;
            let model_b = value(&reg, OTHER_BASE, &Scope::new()).await;
            one_latch.notify_one();
            (model, model_b)
        })
    };
    // `SecondaryBase.connected_to(shard: :one, role: :secondary)`: only SecondaryBase swaps.
    let scope = Scope::new()
        .on(&[SECONDARY_BASE])
        .connected_to(SECONDARY, ONE);
    default_latch.notify_one();
    check("L620", &value(&reg, SECONDARY_BASE, &scope).await);
    check("L621", &value(&reg, OTHER_BASE, &scope).await);
    // `SomeOtherBase.connected_to(shard: :one, role: :secondary)` inside it: both swap now.
    let both = scope.on(&[OTHER_BASE]).connected_to(SECONDARY, ONE);
    check("L624", &value(&reg, SECONDARY_BASE, &both).await);
    check("L625", &value(&reg, OTHER_BASE, &both).await);
    one_latch.notified().await;
    let (model, model_b) = thread.await.unwrap();
    check("L613", &model);
    check("L614", &model_b);
    drop(cx);
}
