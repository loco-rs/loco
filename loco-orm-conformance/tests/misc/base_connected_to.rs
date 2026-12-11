//! `base_test.rb`, `connected_to`, `connecting_to` and `connected_to_many` on abstract classes (D2938). An abstract class is a `Base` the
//! registry knows; `connected_to(role:, shard:)` is a `Scope`, `connecting_to` is the scope kept for the rest of the block, and
//! `connected_to_many([A, B], role:)` is `Scope::on(&[A, B])`. `current_preventing_writes` is the routed executor's refusal.
use loco_orm::{Base, Registry, Role, Scope, ShardKey};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

const ACTIVE_RECORD_BASE: Base = Base("ActiveRecord::Base");
const FIRST: Base = Base("FirstAbstractClass");
const SECOND: Base = Base("SecondAbstractClass");

fn registry(cx: &Cx) -> Registry {
    let db = || cx.db().clone();
    Registry::new()
        .connect(ACTIVE_RECORD_BASE, ShardKey::DEFAULT, db())
        .connect(FIRST, ShardKey::DEFAULT, db())
        .connect(SECOND, ShardKey::DEFAULT, db())
}

/// `Base.connected_to?(role:, shard:)` under `scope`.
fn connected_to(reg: &Registry, base: Base, scope: &Scope, role: Role, shard: ShardKey) -> bool {
    reg.route(base, scope)
        .is_ok_and(|r| r.role() == role && r.shard() == shard)
}

fn preventing(reg: &Registry, base: Base, scope: &Scope) -> bool {
    reg.route(base, scope).unwrap().is_preventing_writes()
}

#[tokio::test]
async fn base__test_can_call_connected_to_with_role_and_shard_on_abstract_classes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let scope = Scope::new()
        .on(&[SECOND])
        .connected_to(Role::Reading, ShardKey::DEFAULT);
    check(
        "L1965",
        &connected_to(&reg, SECOND, &scope, Role::Reading, ShardKey::DEFAULT),
    );
}

#[tokio::test]
async fn base__test_connecting_to_with_role() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let scope = Scope::new().on(&[SECOND]).role(Role::Reading);
    check(
        "L1980",
        &connected_to(&reg, SECOND, &scope, Role::Reading, ShardKey::DEFAULT),
    );
    check("L1981", &preventing(&reg, SECOND, &scope));
}

#[tokio::test]
async fn base__test_connecting_to_with_role_and_shard() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let scope = Scope::new()
        .on(&[SECOND])
        .connected_to(Role::Reading, ShardKey::DEFAULT);
    check(
        "L1989",
        &connected_to(&reg, SECOND, &scope, Role::Reading, ShardKey::DEFAULT),
    );
}

#[tokio::test]
async fn base__test_connecting_to_with_prevent_writes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let scope = Scope::new()
        .on(&[SECOND])
        .role_preventing(Role::Writing, true);
    check(
        "L1997",
        &connected_to(&reg, SECOND, &scope, Role::Writing, ShardKey::DEFAULT),
    );
    check("L1998", &preventing(&reg, SECOND, &scope));
}

#[tokio::test]
async fn base__test_connected_to_many_sets_prevent_writes_if_role_is_reading() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let scope = Scope::new().on(&[SECOND]).role(Role::Reading);
    check("L2017", &preventing(&reg, SECOND, &scope));
    check("L2018", &preventing(&reg, ACTIVE_RECORD_BASE, &scope));
}

#[tokio::test]
async fn base__test_connected_to_many_with_a_single_argument_for_classes() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let scope = Scope::new().on(&[SECOND]).role(Role::Reading);
    check("L2024", &preventing(&reg, SECOND, &scope));
    check("L2025", &preventing(&reg, ACTIVE_RECORD_BASE, &scope));
}

#[tokio::test]
async fn base__test_connected_to_many_with_a_multiple_classes_without_brackets_works() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&[]).await;
    let reg = registry(&cx);
    let scope = Scope::new().on(&[FIRST, SECOND]).role(Role::Reading);
    check("L2031", &preventing(&reg, FIRST, &scope));
    check("L2032", &preventing(&reg, SECOND, &scope));
    check("L2033", &preventing(&reg, ACTIVE_RECORD_BASE, &scope));
}
