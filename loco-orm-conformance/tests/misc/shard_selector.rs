//! `shard_selector_test.rb` (D2948): Rails' `ShardSelector` middleware as `loco_orm::ShardSelector`. The resolver names the
//! request's shard, `call` runs the app under that scope, `lock` (default) prohibits a shard swap inside the request, and `on`
//! (Rails `class_name:`) limits both to some bases. Rails' Rack response `[200, {}, ["body"]]` is what the app returns.
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;
use serde_json::json;

const PRIMARY: Base = Base("ActiveRecord::Base");
const SHARD_ONE: ShardKey = ShardKey("shard_one");

fn registry(cx: &Cx, bases: &[Base]) -> Registry {
    let mut reg = Registry::new();
    for base in bases {
        reg = reg
            .connect(*base, ShardKey::DEFAULT, cx.db().clone())
            .connect(*base, SHARD_ONE, cx.db().clone());
    }
    reg
}

/// `Base.connected_to?(role: :writing, shard: :shard_one)` under `scope`.
fn connected(reg: &Registry, base: Base, scope: &Scope, shard: ShardKey) -> bool {
    reg.route(base, scope)
        .is_ok_and(|r| r.role() == Role::Writing && r.shard() == shard)
}

fn rack() -> serde_json::Value {
    json!([200, {}, ["body"]])
}

#[tokio::test]
async fn shard_selector__test_middleware_locks_to_shard_by_default() {
    let cx = Cx::new(&[]).await;
    let _ = registry(&cx, &[PRIMARY]);
    let selector = loco_orm::ShardSelector::new(|| SHARD_ONE);
    let response = selector.call(|scope| {
        check_held(
            "L11",
            &["assert_predicate"],
            scope.shard_swapping_prohibited(PRIMARY),
        );
        rack()
    });
    check("L15", &response);
}

#[tokio::test]
async fn shard_selector__test_middleware_can_turn_off_lock_option() {
    let cx = Cx::new(&[]).await;
    let _ = registry(&cx, &[PRIMARY]);
    let selector = loco_orm::ShardSelector::new(|| SHARD_ONE).lock(false);
    let response = selector.call(|scope| {
        check_held(
            "L20",
            &["refute_predicate"],
            !scope.shard_swapping_prohibited(PRIMARY),
        );
        rack()
    });
    check("L24", &response);
}

#[tokio::test]
async fn shard_selector__test_middleware_can_change_shards() {
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx, &[PRIMARY]);
    let selector = loco_orm::ShardSelector::new(|| SHARD_ONE);
    let response = selector.call(|scope| {
        check_held(
            "L29",
            &["assert"],
            connected(&reg, PRIMARY, scope, SHARD_ONE),
        );
        rack()
    });
    check("L33", &response);
}

#[tokio::test]
async fn shard_selector__test_middleware_can_handle_string_shards() {
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx, &[PRIMARY]);
    // The resolver returns the name as text (`"shard_one"`), as Rails' resolver may.
    let selector = loco_orm::ShardSelector::new(|| {
        ShardKey(Box::leak("shard_one".to_owned().into_boxed_str()))
    });
    let response = selector.call(|scope| {
        check_held(
            "L38",
            &["assert"],
            connected(&reg, PRIMARY, scope, SHARD_ONE),
        );
        rack()
    });
    check("L42", &response);
}

#[tokio::test]
async fn shard_selector__test_middleware_can_do_granular_database_connection_switching() {
    let cx = Cx::new(&[]).await;
    let model = Base("ShardSelectorTestModel");
    let reg = registry(&cx, &[PRIMARY, model]);
    let selector = loco_orm::ShardSelector::new(|| SHARD_ONE).on(&[model]);
    let mut shard = None;
    let response = selector.call(|scope| {
        check_held(
            "L67",
            &["refute"],
            !connected(&reg, PRIMARY, scope, SHARD_ONE),
        );
        check_held("L68", &["assert"], connected(&reg, model, scope, SHARD_ONE));
        shard = reg.route(model, scope).ok().map(|r| r.shard());
        rack()
    });
    check("L72", &response);
    check("L73", &Sym::new(shard.map_or("", |s| s.0)));
}
