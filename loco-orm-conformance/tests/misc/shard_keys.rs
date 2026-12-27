//! `shard_keys_test.rb` (D2932): `shard_keys`, `sharded?` and `connected_to_all_shards` on a typed `Registry`.
//! Rails' `UnshardedBase.connects_to database: { writing: :primary }` and `ShardedBase.connects_to shards: { .. }` are
//! `Registry::connect` calls; a model's base is the `Base` it hangs off, so `ShardedModel` shows what `ShardedBase` does.
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

const ACTIVE_RECORD_BASE: Base = Base("ActiveRecord::Base");
const UNSHARDED: Base = Base("UnshardedBase");
const SHARDED: Base = Base("ShardedBase");

/// `class UnshardedModel < UnshardedBase` and `class ShardedModel < ShardedBase`.
#[model(table_name = "topics", database = "UnshardedBase")]
pub struct UnshardedModel {
    pub id: Id<UnshardedModel>,
}

#[model(table_name = "topics", database = "ShardedBase")]
pub struct ShardedModel {
    pub id: Id<ShardedModel>,
}

fn registry(cx: &Cx) -> Registry {
    let db = || cx.db().clone();
    Registry::new()
        .connect(UNSHARDED, ShardKey::DEFAULT, db())
        .connect(SHARDED, ShardKey("shard_one"), db())
        .connect(SHARDED, ShardKey("shard_two"), db())
}

fn syms(keys: Vec<ShardKey>) -> Vec<Sym> {
    keys.into_iter().map(|k| Sym::new(k.0)).collect()
}

/// `connection_pool.db_config.name`: the shard, with `_reading` for the reading role.
fn name_of(r: &loco_orm::Routed) -> String {
    if r.role() == Role::Reading {
        format!("{}_reading", r.shard().0)
    } else {
        r.shard().0.to_owned()
    }
}

#[tokio::test]
async fn shard_keys__test_connects_to_sets_shard_keys() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    check("L68", &syms(reg.shard_keys(ACTIVE_RECORD_BASE)));
    check("L69", &syms(reg.shard_keys(SHARDED)));
}

#[tokio::test]
async fn shard_keys__test_connects_to_sets_shard_keys_for_descendents() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    // `ShardedModel` is a model of `ShardedBase`: its shards are the base's.
    check(
        "L73",
        &syms(registry(&cx).shard_keys(ShardedModel::DATABASE)),
    );
}

#[tokio::test]
async fn shard_keys__test_sharded() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    check("L77", &reg.sharded(ACTIVE_RECORD_BASE));
    check("L78", &reg.sharded(UNSHARDED));
    check("L79", &reg.sharded(UnshardedModel::DATABASE));
    check("L81", &reg.sharded(SHARDED));
    check("L82", &reg.sharded(ShardedModel::DATABASE));
}

#[tokio::test]
async fn shard_keys__test_connected_to_all_shards() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let names = |base| {
        reg.route_all_shards(base, &Scope::new())
            .unwrap()
            .iter()
            .map(name_of)
            .collect::<Vec<_>>()
    };
    check("L94", &names(UNSHARDED));
    check("L95", &names(SHARDED));
}

#[tokio::test]
async fn shard_keys__test_connected_to_all_shards_can_switch_each_to_reading_role() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let names: Vec<String> = reg
        .route_all_shards(SHARDED, &Scope::new().role(Role::Reading))
        .unwrap()
        .iter()
        .map(name_of)
        .collect();
    check("L112", &names);
}

#[tokio::test]
async fn shard_keys__test_connected_to_all_shards_respects_preventing_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    check(
        "L116",
        &reg.route(SHARDED, &Scope::new().shard(ShardKey("shard_one")))
            .unwrap()
            .is_preventing_writes(),
    );
    let prevented: Vec<bool> = reg
        .route_all_shards(
            SHARDED,
            &Scope::new().role(Role::Writing).preventing_writes(true),
        )
        .unwrap()
        .iter()
        .map(loco_orm::Routed::is_preventing_writes)
        .collect();
    check("L122", &prevented);
}
