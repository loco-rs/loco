//! `database_selector_test.rb` (D2711), the resolver rows: which role a request runs under, given the session's last write
//! and the delay. Rails' `Resolver` with a session store is `DatabaseSelector` (a value holding the delay and the last write
//! time); `scope(now, read_request)` is the role swap the middleware makes, and `Registry::route` is
//! `ActiveRecord::Base.connected_to?(role:)` / `preventing_writes?` read back from the routed executor.
//!
//! `Session` / `Resolver` / `SelectorContext` are Rails' `Resolver::Session`, `Resolver` and a subclass of the session
//! (`custom_context`); the session store is a value the test holds. A request's verb chooses the role
//! (`DatabaseSelector::is_reading_method`), unless the caller says otherwise.
use std::sync::Arc;
use std::time::Duration;

use loco_orm::{
    Base, DatabaseSelector, Registry, Resolver, Role, Routed, Scope, SelectorContext, Session,
};
use loco_orm_conformance::models::People;
use loco_orm_conformance::oracle::{check_err, check_held, rails_skipped, Dialect as TestDialect};
use loco_orm_conformance::prelude::*;

const BASE: Base = Base("ActiveRecord::Base");

fn registry(cx: &Cx) -> Registry {
    Registry::new().connect(BASE, loco_orm::ShardKey::DEFAULT, cx.db().clone())
}

/// `called = true` inside `resolver.read { .. }`: work done under the scope reaches the database.
async fn ran(routed: &Routed) -> bool {
    People::query().count().on(routed).await.is_ok()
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
    check("L49", &ran(&routed).await);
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
        .route(BASE, &scope.role_preventing(Role::Writing, false))
        .unwrap();
    check("L68", &(explicit.role() == Role::Writing));
    check("L69", &!explicit.is_preventing_writes());
    // Back to reading
    let restored = reg.route(BASE, &scope).unwrap();
    check("L72", &(restored.role() == Role::Reading));
    check("L73", &restored.is_preventing_writes());
    check("L75", &ran(&restored).await);
}

#[tokio::test]
async fn database_selector__test_read_from_primary() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let session = DatabaseSelector::new(Duration::from_secs(2)).after_write(now());
    let routed = read_role(&reg, &session);
    check("L87", &(routed.role() == Role::Writing));
    check("L89", &ran(&routed).await);
}

#[tokio::test]
async fn database_selector__test_write_to_primary() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reg = &reg;
    let mut resolver = Resolver::new(Session::new(None::<i64>));
    // Session should start empty
    check("L96", resolver.context().store());
    let (role, called) = resolver.write(now(), |scope| wrote(reg, scope)).await;
    check("L100", &role);
    check("L103", &called);
    // and be populated by the last write time
    check_held("L106", &["assert"], resolver.context().store().is_some());
}

#[tokio::test]
async fn database_selector__test_read_from_replica_with_no_delay() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reg = &reg;
    let mut resolver = Resolver::new(Session::new(None::<i64>)).delay(Duration::ZERO);
    // Session should start empty
    check("L260", resolver.context().store());
    let (role, called) = resolver.write(now(), |scope| wrote(reg, scope)).await;
    check("L264", &role);
    check("L267", &called);
    // and be populated by the last write time
    check_held("L270", &["assert"], resolver.context().store().is_some());
    let read = writing(reg, &resolver.read(now()));
    check("L274", &(read.role() == Role::Reading));
    check("L277", &ran(&read).await);
}

fn writing(reg: &Registry, scope: &Scope) -> Routed {
    reg.route(BASE, scope).expect("the scope routes")
}

/// The block of `resolver.write { .. }`: whether it is on the writing role, and whether it ran.
async fn wrote(reg: &Registry, scope: Scope) -> (bool, bool) {
    let routed = writing(reg, &scope);
    (is_writing(&routed), ran(&routed).await)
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
    let (role, called) = resolver.write(now(), |scope| wrote(reg, scope)).await;
    check("L128", &role);
    check("L131", &called);
    let mut response = serde_json::Map::new();
    resolver.update_context(&mut response);
    check_held(
        "L136",
        &["assert"],
        resolver.context().session.store().is_some(),
    );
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
            let role = is_writing(&routed);
            let called = ran(&routed).await;
            (
                People::find(Id::new(999_999)).on(&routed).await,
                role,
                called,
            )
        })
        .await;
    check_err("L148", &found.0.map(|_| ()));
    check("L148/1:assert", &found.1);
    check("L155", &found.2);
    check_held("L158", &["assert"], resolver.context().store().is_some());
}

#[tokio::test]
async fn database_selector__test_read_from_primary_with_options() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reg = &reg;
    let mut resolver = Resolver::new(Session::new(None::<i64>)).delay(Duration::from_secs(5));
    check("L165", resolver.context().store());
    let (role, called) = resolver.write(now(), |scope| wrote(reg, scope)).await;
    check("L169", &role);
    check("L172", &called);
    check_held("L175", &["assert"], resolver.context().store().is_some());
    let read = writing(reg, &resolver.read(now()));
    check("L179", &is_writing(&read));
    check("L182", &ran(&read).await);
}

#[tokio::test]
async fn database_selector__test_preventing_writes_turns_off_for_primary_write() {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reg = &reg;
    let mut resolver = Resolver::new(Session::new(None::<i64>)).delay(Duration::from_secs(5));
    check("L189", resolver.context().store());
    let (role, called) = resolver.write(now(), |scope| wrote(reg, scope)).await;
    check("L193", &role);
    check("L196", &called);
    check_held("L199", &["assert"], resolver.context().store().is_some());
    let read = writing(reg, &resolver.read(now()));
    check("L204", &is_writing(&read));
    check("L205", &read.is_preventing_writes());
    let nested = resolver
        .write(now(), |scope| async move {
            let routed = writing(reg, &scope);
            (
                is_writing(&routed),
                !routed.is_preventing_writes(),
                ran(&routed).await,
            )
        })
        .await;
    check("L209", &nested.0);
    check("L210", &nested.1);
    check("L215", &nested.2);
    check("L216", &ran(&read).await);
}

// ---- the middleware rows and the threaded row (D2939): the selector's scope is a value, so a request is a function of it ----

/// A Rack response, made by the app under the role the scope routes to.
struct Response(i64, serde_json::Value, Vec<&'static str>);

impl loco_orm_conformance::ser::Ser for Response {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!([self.0, self.1, self.2])
    }
}

/// `middleware.call("REQUEST_METHOD" => method)`: the response of an app that is asked whether it runs under `role`.
/// The middleware itself, `SelectDatabase`, is loco-rs' and is tested there (`src/db/selector.rs`): what is checked here
/// is the role it asks this crate for.
async fn called(method: &str, role: Role, connected_to: &str, response: &str) {
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let reads = DatabaseSelector::is_reading_method(method);
    let scope = DatabaseSelector::new(Duration::from_secs(2)).scope(now(), reads);
    let routed = reg.route(BASE, &scope).unwrap();
    check(connected_to, &(routed.role() == role));
    let status = if ran(&routed).await { 200 } else { 500 };
    check(
        response,
        &Response(status, serde_json::json!({}), vec!["body"]),
    );
}

#[tokio::test]
async fn database_selector__test_the_middleware_chooses_writing_role_with_post_request() {
    called("POST", Role::Writing, "L282", "L287").await;
}

#[tokio::test]
async fn database_selector__test_the_middleware_chooses_reading_role_with_get_request() {
    called("GET", Role::Reading, "L292", "L298").await;
}

#[tokio::test]
async fn database_selector__test_the_middleware_chooses_reading_role_with_post_request_if_resolver_tells_it_to(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    // `ReadonlyResolver#reading_request?` is true for every request, a POST too: the caller says so. The middleware does
    // with `SelectDatabase::reading_when`, which loco-rs has and tests.
    let scope = DatabaseSelector::new(Duration::from_secs(2)).scope(now(), true);
    let routed = reg.route(BASE, &scope).unwrap();
    let app = async {
        check("L309", &(routed.role() == Role::Reading));
        let status = if ran(&routed).await { 200 } else { 500 };
        Response(status, serde_json::json!({}), vec!["body"])
    };
    check("L315", &app.await);
}

#[tokio::test]
async fn database_selector__test_preventing_writes_works_in_a_threaded_environment() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(&["people"]).await;
    let reg = registry(&cx);
    let mut session = Session::new(None::<i64>);
    session.update_last_write(now());
    // One session store, three requests: each has a resolver over it.
    let store = *session.store();
    let resolver = move || Resolver::new(Session::new(store)).delay(Duration::from_secs(5));
    let inside_preventing = Arc::new(tokio::sync::Notify::new());
    let finished_checking = Arc::new(tokio::sync::Notify::new());
    let state = |routed: &Routed| (is_writing(routed), routed.is_preventing_writes());

    let t1 = {
        let (reg, inside, finished) = (
            reg.clone(),
            inside_preventing.clone(),
            finished_checking.clone(),
        );
        tokio::spawn(async move {
            let scope = resolver().read(now());
            // The write block of `t2` is open while this one looks at its own scope.
            inside.notified().await;
            let seen = state(&writing(&reg, &scope));
            finished.notify_one();
            seen
        })
    };
    let t2 = {
        let reg = reg.clone();
        tokio::spawn(async move {
            let reg = &reg;
            resolver()
                .write(now(), |scope| async move {
                    let seen = state(&writing(reg, &scope));
                    inside_preventing.notify_one();
                    finished_checking.notified().await;
                    seen
                })
                .await
        })
    };
    let t3 = tokio::spawn(async move { state(&writing(&reg, &resolver().read(now()))) });
    let (t1, t2, t3) = (t1.await.unwrap(), t2.await.unwrap(), t3.await.unwrap());
    check("L229", &t1.0);
    check("L230", &t1.1);
    check("L237", &t2.0);
    check("L238", &!t2.1);
    check("L246", &t3.0);
    check("L247", &t3.1);
}
