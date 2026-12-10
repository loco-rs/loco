//! `connection_adapters/connection_handlers_sharding_db_test.rb` (D2708), the rows a typed `Registry` shows: the
//! `ConnectionNotDefined` messages, `prohibit_shard_swapping`, an unknown shard having no pool. Rails' class-level
//! `connects_to` / `connected_to` is `Registry::connect` / `Registry::route` over a `Scope`; nothing is ambient.
//!
//! Not ported: `ActiveRecord::ConnectionNotDefined` is not in `oracle/mappings.toml`, so the `assert_raises` line
//! itself is not checked (the message, which is the subject of the test, is); `error.connection_name`, `.shard`
//! and `.role` are Rails exception attributes with no counterpart (`Error::Configuration` carries the text).
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::oracle::{check_err, rails_skipped};
use loco_orm_conformance::prelude::*;

const BASE: Base = Base("ActiveRecord::Base");

fn registry(cx: &Cx, shards: &[ShardKey]) -> Registry {
    shards
        .iter()
        .fold(Registry::new(), |r, s| r.connect(BASE, *s, cx.db().clone()))
}

fn message<T>(r: loco_orm::Result<T>) -> String {
    match r {
        Err(loco_orm::Error::Configuration(text)) => text,
        other => panic!(
            "the shard was not refused as a configuration error: {:?}",
            other.err()
        ),
    }
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_calling_connected_to_on_a_non_existent_shard_raises(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx, &[ShardKey::DEFAULT]);
    let scope = Scope::new()
        .on(&[BASE])
        .connected_to(Role::Reading, ShardKey("foo"));
    check("L303", &message(reg.route(BASE, &scope)));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_calling_connected_to_on_a_default_role_for_non_existent_shard_raises(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx, &[ShardKey::DEFAULT]);
    let scope = Scope::new().shard(ShardKey("foo"));
    check("L338", &message(reg.route(BASE, &scope)));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_cannot_swap_shards_while_prohibited(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx, &[ShardKey::DEFAULT, ShardKey("shard_one")]);
    let scope = Scope::new().on(&[BASE]).prohibit_shard_swapping();
    let scope = scope
        .on(&[BASE])
        .connected_to(Role::Reading, ShardKey::DEFAULT);
    check_err("L361", &reg.route(BASE, &scope).map(|_| ()));
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_can_swap_roles_while_shard_swapping_is_prohibited(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx, &[ShardKey::DEFAULT]);
    let scope = Scope::new()
        .on(&[BASE])
        .prohibit_shard_swapping()
        .role(Role::Reading);
    // `assert_nothing_raised`: the block returns nil.
    let returned: Option<bool> = reg
        .route(BASE, &scope)
        .map(|_| None)
        .expect("a role swap is allowed");
    check("L387", &returned);
}

#[tokio::test]
async fn connection_adapters__connection_handlers_sharding_db__test_retrieve_connection_pool_with_invalid_shard(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx, &[ShardKey::DEFAULT]);
    let unknown = reg
        .route(BASE, &Scope::new().shard(ShardKey("foo")))
        .ok()
        .map(|_| true);
    check("L289", &unknown);
}
