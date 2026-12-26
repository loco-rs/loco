//! `connection_adapters/connection_handlers_sharding_db_test.rb` (D2708), the rows a typed `Registry` shows: the
//! `ConnectionNotDefined` messages, `prohibit_shard_swapping`, an unknown shard having no pool. Rails' class-level
//! `connects_to` / `connected_to` is `Registry::connect` / `Registry::route` over a `Scope`; nothing is ambient.
//!
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::{check_err, check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

const BASE: Base = Base("ActiveRecord::Base");

fn registry(cx: &Cx, shards: &[ShardKey]) -> Registry {
    shards
        .iter()
        .fold(Registry::new(), |r, s| r.connect(BASE, *s, cx.db().clone()))
}

/// The refusal's `ConnectionNotDefined`: its message and Rails' attributes `connection_name`, `shard`, `role`.
fn refused<T>(r: loco_orm::Result<T>) -> (String, String, Sym, Sym) {
    match r {
        Err(loco_orm::Error::ConnectionNotDefined {
            connection_name,
            shard,
            role,
        }) => {
            let text =
                loco_orm::Error::connection_not_defined_text(&connection_name, &shard, &role);
            (text, connection_name, Sym::new(&shard), Sym::new(&role))
        }
        other => panic!(
            "the shard was not refused as ConnectionNotDefined: {:?}",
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
    check_err("L297", &reg.route(BASE, &scope).map(|_| ()));
    let (text, connection_name, shard, role) = refused(reg.route(BASE, &scope));
    check("L303", &text);
    check("L304", &connection_name);
    check("L305", &shard);
    check("L306", &role);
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
    check_err("L332", &reg.route(BASE, &scope).map(|_| ()));
    let (text, connection_name, shard, role) = refused(reg.route(BASE, &scope));
    check("L338", &text);
    check("L339", &connection_name);
    check("L340", &shard);
    check("L341", &role);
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
    let found = |shard| reg.retrieve_connection_pool(BASE, shard).is_some();
    check_held("L288", &["refute_nil"], found(ShardKey::DEFAULT));
    check("L289", &found(ShardKey("foo")).then_some(true));
}
