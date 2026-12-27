//! Helpers of unit XM's PostgreSQL ports.
use loco_orm::{raw, Db};

/// A connection to the test's own database as a role that is not a superuser (Rails' tests patch
/// `execute` to fail the `DISABLE TRIGGER ALL` statement with `PG::InsufficientPrivilege`; a real
/// unprivileged role fails the same statement).
pub async fn nosuper_db(admin: &Db) -> Db {
    let name = raw::query::<(String,)>("SELECT current_database()")
        .one()
        .on(admin)
        .await
        .unwrap()
        .0;
    let _ = raw::execute("CREATE ROLE xm_nosuper LOGIN PASSWORD 'xm'")
        .run()
        .on(admin)
        .await;
    raw::execute("GRANT ALL ON SCHEMA public TO xm_nosuper")
        .run()
        .on(admin)
        .await
        .unwrap();
    raw::execute("GRANT ALL ON ALL TABLES IN SCHEMA public TO xm_nosuper")
        .run()
        .on(admin)
        .await
        .unwrap();
    let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
    let (scheme, rest) = url.split_once("://").unwrap();
    let host = rest.rsplit_once('@').map_or(rest, |(_, h)| h);
    let host = host.split_once('/').map_or(host, |(h, _)| h);
    Db::connect(&format!("{scheme}://xm_nosuper:xm@{host}/{name}"))
        .await
        .unwrap()
}

/// The text of every `tracing` event at `WARN` or `ERROR` emitted while `f` runs (Rails' `capture(:stderr)` of `warn`).
pub async fn captured_warnings<T>(f: impl std::future::Future<Output = T>) -> (T, String) {
    use std::sync::{Arc, Mutex};
    use tracing::field::{Field, Visit};
    struct Collect(Arc<Mutex<String>>);
    struct Text<'a>(&'a mut String);
    impl Visit for Text<'_> {
        fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
            if field.name() == "message" {
                let _ = std::fmt::Write::write_fmt(&mut *self.0, format_args!("{value:?}\n"));
            }
        }
    }
    impl tracing::Subscriber for Collect {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            if *event.metadata().level() > tracing::Level::WARN {
                return;
            }
            let mut out = self.0.lock().unwrap();
            event.record(&mut Text(&mut out));
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }
    let sink = Arc::new(Mutex::new(String::new()));
    let guard = tracing::subscriber::set_default(Collect(sink.clone()));
    let out = f.await;
    drop(guard);
    let text = sink.lock().unwrap().clone();
    (out, text)
}

/// A connection to the test's own database, opened with `options` applied to its URL.
pub async fn connect_same_db(
    admin: &Db,
    options: impl FnOnce(loco_orm::ConnectOptions) -> loco_orm::ConnectOptions,
) -> Db {
    let name = raw::query::<(String,)>("SELECT current_database()")
        .one()
        .on(admin)
        .await
        .unwrap()
        .0;
    let url = std::env::var("ORM_PG_URL").expect("ORM_PG_URL");
    let (scheme, rest) = url.split_once("://").unwrap();
    let (auth, host) = rest.rsplit_once('@').map_or(("", rest), |(a, h)| (a, h));
    let host = host.split_once('/').map_or(host, |(h, _)| h);
    let at = if auth.is_empty() {
        String::new()
    } else {
        format!("{auth}@")
    };
    Db::connect_with(options(loco_orm::ConnectOptions::new(format!(
        "{scheme}://{at}{host}/{name}"
    ))))
    .await
    .unwrap()
}
