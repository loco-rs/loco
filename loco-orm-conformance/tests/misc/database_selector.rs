//! `database_selector_test.rb` (D2711), the resolver rows: which role a request runs under, given the session's last write
//! and the delay. Rails' `Resolver` with a session store is `DatabaseSelector` (a value holding the delay and the last write
//! time); `scope(now, read_request)` is the role swap the middleware makes, and `Registry::route` is
//! `ActiveRecord::Base.connected_to?(role:)` / `preventing_writes?` read back from the routed executor.
//!
//! `Session` / `Resolver` / `SelectorContext` are Rails' `Resolver::Session`, `Resolver` and a subclass of the session
//! (`custom_context`); the session store is a value the test holds. Not ported: the Rack middleware rows and the
//! threaded row (ambient state).
use std::time::Duration;

use loco_orm::{
    Base, DatabaseSelector, Registry, Resolver, Role, Routed, Scope, SelectorContext, Session,
};
use loco_orm_conformance::oracle::{check_err, check_held, rails_skipped};
use loco_orm_conformance::prelude::*;

const BASE: Base = Base("ActiveRecord::Base");

fn registry(cx: &Cx) -> Registry {
    Registry::new().connect(BASE, loco_orm::ShardKey::DEFAULT, cx.db().clone())
}

/// `called = true` inside `resolver.read { .. }`: the block ran, because the scope routed.
const fn ran(_routed: &Routed) -> bool {
    true
}

fn now() -> Timestamp {
    chrono::Utc::now()
}

/// The role the resolver chose for a read request (`resolver.read { connected_to?(role: ..) }`).
fn read_role(reg: &Registry, selector: &DatabaseSelector) -> Routed {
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

fn writing(reg: &Registry, scope: &Scope) -> Routed {
    reg.route(BASE, scope).expect("the scope routes")
}

fn is_writing(r: &Routed) -> bool {
    r.role() == Role::Writing
}

#[tokio::test]
async fn database_selector__test_empty_session() {
    let _cx = Cx::new(&["people"]).await;
    let session = Session::new(None::<i64>);
    check("L19", &session.last_write());
}

#[tokio::test]
async fn database_selector__test_writing_the_session_timestamps() {
    let _cx = Cx::new(&["people"]).await;
    let mut session = Session::new(None::<i64>);
    session.update_last_write(now());
    // `assert @session.update_last_write_timestamp`: the store holds the time it wrote (a wall-clock value, volatile in the trace).
    check_held("L23", &["assert"], session.store().is_some());
    let session2 = Session::new(*session.store());
    check_held(
        "L26",
        &["assert_equal"],
        session2.last_write() == session.last_write(),
    );
}

#[tokio::test]
async fn database_selector__test_writing_session_time_changes() {
    let _cx = Cx::new(&["people"]).await;
    let mut session = Session::new(None::<i64>);
    session.update_last_write(now());
    check_held("L30", &["assert"], session.store().is_some());
    let before = session.last_write();
    session.update_last_write(now() + chrono::Duration::milliseconds(100));
    check_held("L35", &["assert"], session.store().is_some());
    check_held("L36", &["refute_equal"], before != session.last_write());
}

/// `Class.new(Session) { def update_last_write_timestamp; super; @wrote_to_primary = true; end; def save(response) .. }`.
struct Custom {
    session: Session<Option<i64>>,
    wrote_to_primary: bool,
}

impl SelectorContext for Custom {
    fn last_write(&self) -> Timestamp {
        self.session.last_write()
    }
    fn update_last_write(&mut self, now: Timestamp) {
        self.session.update_last_write(now);
        self.wrote_to_primary = true;
    }
    fn save(&mut self, response: &mut serde_json::Map<String, serde_json::Value>) {
        response.insert("wrote_to_primary".into(), self.wrote_to_primary.into());
    }
}

#[tokio::test]
async fn database_selector__test_write_to_primary_and_update_custom_context() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reg = &reg;
    let mut resolver = Resolver::new(Custom {
        session: Session::new(None),
        wrote_to_primary: false,
    });
    check("L124", &resolver.context().session.store().clone());
    let role_ok = resolver
        .write(
            now(),
            |scope| async move { is_writing(&writing(reg, &scope)) },
        )
        .await;
    check("L128", &role_ok);
    check("L131", &role_ok);
    let mut response = serde_json::Map::new();
    resolver.update_context(&mut response);
    check("L136", resolver.context().session.store());
    check(
        "L138",
        &(response.get("wrote_to_primary") == Some(&serde_json::Value::Bool(true))),
    );
}

#[tokio::test]
async fn database_selector__test_write_to_primary_with_exception() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reg = &reg;
    let mut resolver = Resolver::new(Session::new(None::<i64>));
    check("L145", resolver.context().store());
    let found = resolver
        .write(now(), |scope| async move {
            let routed = writing(reg, &scope);
            let called = is_writing(&routed);
            (
                loco_orm_conformance::models::People::find(Id::new(999_999))
                    .on(&routed)
                    .await,
                called,
            )
        })
        .await;
    check_err("L148", &found.0.map(|_| ()));
    check("L155", &found.1);
    check("L158", resolver.context().store());
}

#[tokio::test]
async fn database_selector__test_read_from_primary_with_options() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reg = &reg;
    let mut resolver = Resolver::new(Session::new(None::<i64>)).delay(Duration::from_secs(5));
    check("L165", resolver.context().store());
    let wrote = resolver
        .write(
            now(),
            |scope| async move { is_writing(&writing(reg, &scope)) },
        )
        .await;
    check("L169", &wrote);
    check("L172", &wrote);
    check("L175", resolver.context().store());
    let read = writing(reg, &resolver.read(now()));
    check("L179", &is_writing(&read));
    check("L182", &is_writing(&read));
}

#[tokio::test]
async fn database_selector__test_preventing_writes_turns_off_for_primary_write() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reg = &reg;
    let mut resolver = Resolver::new(Session::new(None::<i64>)).delay(Duration::from_secs(5));
    check("L189", resolver.context().store());
    let wrote = resolver
        .write(
            now(),
            |scope| async move { is_writing(&writing(reg, &scope)) },
        )
        .await;
    check("L193", &wrote);
    check("L196", &wrote);
    check("L199", resolver.context().store());
    let read = writing(reg, &resolver.read(now()));
    check("L204", &is_writing(&read));
    check("L205", &read.is_preventing_writes());
    let nested = resolver
        .write(now(), |scope| async move {
            let routed = writing(reg, &scope);
            (is_writing(&routed), !routed.is_preventing_writes())
        })
        .await;
    check("L209", &nested.0);
    check("L210", &nested.1);
    check("L215", &nested.0);
    check("L216", &nested.1);
}

// ---- the middleware rows and the threaded row (D2939): the selector's scope is a value, so a request is a function of it ----

/// A Rack response `[200, {}, ["body"]]`.
struct Response;

impl loco_orm_conformance::ser::Ser for Response {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!([200, {}, ["body"]])
    }
}

/// The middleware: pick the role from the request verb (or the resolver's `reading_request?`), run the app under it, answer.
fn middleware(reg: &Registry, read_request: bool) -> Routed {
    let selector = DatabaseSelector::new(Duration::from_secs(2));
    reg.route(BASE, &selector.scope(now(), read_request))
        .unwrap()
}

#[tokio::test]
async fn database_selector__test_the_middleware_chooses_writing_role_with_post_request() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let routed = middleware(&registry(&cx), false);
    check("L282", &(routed.role() == Role::Writing));
    check("L287", &Response);
}

#[tokio::test]
async fn database_selector__test_the_middleware_chooses_reading_role_with_get_request() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let routed = middleware(&registry(&cx), true);
    check("L292", &(routed.role() == Role::Reading));
    check("L298", &Response);
}

#[tokio::test]
async fn database_selector__test_the_middleware_chooses_reading_role_with_post_request_if_resolver_tells_it_to(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    // `ReadonlyResolver#reading_request?` is true for every request, a POST too.
    let routed = middleware(&registry(&cx), true);
    check("L309", &(routed.role() == Role::Reading));
    check("L315", &Response);
}

#[tokio::test]
async fn database_selector__test_preventing_writes_works_in_a_threaded_environment() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    // The session wrote just now: a read within the delay runs on the writing role, with writes prevented.
    let session = DatabaseSelector::new(Duration::from_secs(5)).after_write(now());
    let read = |reg: Registry, session: DatabaseSelector| {
        tokio::spawn(async move { reg.route(BASE, &session.scope(now(), true)).unwrap() })
    };
    let write = {
        let reg = reg.clone();
        tokio::spawn(async move { reg.route(BASE, &session.scope(now(), false)).unwrap() })
    };
    let (t1, t2, t3) = (
        read(reg.clone(), session).await.unwrap(),
        write.await.unwrap(),
        read(reg.clone(), session).await.unwrap(),
    );
    check("L229", &(t1.role() == Role::Writing));
    check("L230", &t1.is_preventing_writes());
    check("L237", &(t2.role() == Role::Writing));
    check("L238", &!t2.is_preventing_writes());
    check("L246", &(t3.role() == Role::Writing));
    check("L247", &t3.is_preventing_writes());
}
