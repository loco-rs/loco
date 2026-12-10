//! `database_selector_test.rb` (D2711), the resolver rows: which role a request runs under, given the session's last write
//! and the delay. Rails' `Resolver` with a session store is `DatabaseSelector` (a value holding the delay and the last write
//! time); `scope(now, read_request)` is the role swap the middleware makes, and `Registry::route` is
//! `ActiveRecord::Base.connected_to?(role:)` / `preventing_writes?` read back from the routed executor.
//!
//! Not ported: `test_empty_session` (`Time.at(0)` as the empty session's timestamp: the empty session has no write time),
//! the Rack middleware rows and the threaded row (ambient state).
use std::time::Duration;

use loco_orm::{Base, DatabaseSelector, Registry, Role, Scope};
use loco_orm_conformance::oracle::rails_skipped;
use loco_orm_conformance::prelude::*;

const BASE: Base = Base("ActiveRecord::Base");

fn registry(cx: &Cx) -> Registry {
    Registry::new().connect(BASE, loco_orm::ShardKey::DEFAULT, cx.db().clone())
}

/// `called = true` inside `resolver.read { .. }`: the block ran, because the scope routed.
fn ran(_routed: &loco_orm::Routed) -> bool {
    true
}

fn now() -> Timestamp {
    chrono::Utc::now()
}

/// The role the resolver chose for a read request (`resolver.read { connected_to?(role: ..) }`).
fn read_role(reg: &Registry, selector: &DatabaseSelector) -> loco_orm::Routed {
    reg.route(BASE, &selector.scope(now(), true))
        .expect("the selector's scope routes")
}

#[tokio::test]
async fn database_selector__test_read_from_replicas() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let session = DatabaseSelector::new(Duration::from_secs(2))
        .after_write(now() - chrono::Duration::seconds(5));
    let routed = read_role(&reg, &session);
    check("L47", &(routed.role() == Role::Reading));
    check("L49", &ran(&routed));
}

#[tokio::test]
async fn database_selector__test_can_write_while_reading_from_replicas_if_explicit() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let session = DatabaseSelector::new(Duration::from_secs(2))
        .after_write(now() - chrono::Duration::seconds(5));
    let scope = session.scope(now(), true);
    let reading = reg.route(BASE, &scope).unwrap();
    check("L64", &(reading.role() == Role::Reading));
    check("L65", &reading.is_preventing_writes());
    // ActiveRecord::Base.connected_to(role: :writing, prevent_writes: false)
    let explicit = reg
        .route(
            BASE,
            &scope.on(&[BASE]).role_preventing(Role::Writing, false),
        )
        .unwrap();
    check("L68", &(explicit.role() == Role::Writing));
    check("L69", &!explicit.is_preventing_writes());
    // Back to reading
    let restored = reg.route(BASE, &scope).unwrap();
    check("L72", &(restored.role() == Role::Reading));
    check("L73", &restored.is_preventing_writes());
    check("L75", &ran(&restored));
}

#[tokio::test]
async fn database_selector__test_read_from_primary() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let session = DatabaseSelector::new(Duration::from_secs(2)).after_write(now());
    let routed = read_role(&reg, &session);
    check("L87", &(routed.role() == Role::Writing));
    check("L89", &ran(&routed));
}

#[tokio::test]
async fn database_selector__test_write_to_primary() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let session = DatabaseSelector::new(Duration::from_secs(2));
    // Session should start empty
    check("L96", &session.last_write().map(|t| t.timestamp_millis()));
    let routed = reg.route(BASE, &session.scope(now(), false)).unwrap();
    check("L100", &(routed.role() == Role::Writing));
    check("L103", &ran(&routed));
    // and be populated by the last write time
    let session = session.after_write(now());
    check("L106", &session.last_write().map(|t| t.timestamp_millis()));
}

#[tokio::test]
async fn database_selector__test_read_from_replica_with_no_delay() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let session = DatabaseSelector::new(Duration::ZERO);
    // Session should start empty
    check("L260", &session.last_write().map(|t| t.timestamp_millis()));
    let routed = reg.route(BASE, &session.scope(now(), false)).unwrap();
    check("L264", &(routed.role() == Role::Writing));
    check("L267", &ran(&routed));
    // and be populated by the last write time
    let session = session.after_write(now());
    check("L270", &session.last_write().map(|t| t.timestamp_millis()));
    let read = reg
        .route(
            BASE,
            &session.scope(now() + chrono::Duration::milliseconds(1), true),
        )
        .unwrap();
    check("L274", &(read.role() == Role::Reading));
    check("L277", &ran(&routed));
}
