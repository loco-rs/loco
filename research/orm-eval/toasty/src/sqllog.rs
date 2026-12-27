//! Captures every SQL statement Toasty sends, via its documented `toasty::query`
//! tracing event (field `db.statement`).
use std::sync::Mutex;
use tracing_subscriber::{Layer, layer::SubscriberExt};

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct SqlLogLayer;

impl<S: tracing::Subscriber> Layer<S> for SqlLogLayer {
    fn on_event(&self, event: &tracing::Event<'_>, _ctx: tracing_subscriber::layer::Context<'_, S>) {
        let target = event.metadata().target();
        if target != "toasty::query" {
            // Transaction control is not reported as a query event (the
            // sqlite driver runs BEGIN/COMMIT/ROLLBACK directly), so record
            // Toasty's own debug messages for it as markers.
            if target.starts_with("toasty") {
                struct M(String);
                impl tracing::field::Visit for M {
                    fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
                        if f.name() == "message" {
                            self.0 = format!("{v:?}");
                        }
                    }
                }
                let mut m = M(String::new());
                event.record(&mut m);
                if m.0.contains("transaction") {
                    LOG.lock().unwrap().push(format!("-- [tracing {target}] {}", m.0));
                }
            }
            return;
        }
        struct V(Option<String>);
        impl tracing::field::Visit for V {
            fn record_str(&mut self, f: &tracing::field::Field, v: &str) {
                if f.name() == "db.statement" {
                    self.0 = Some(v.to_string());
                }
            }
            fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
                if f.name() == "db.statement" && self.0.is_none() {
                    self.0 = Some(format!("{v:?}"));
                }
            }
        }
        let mut v = V(None);
        event.record(&mut v);
        if let Some(s) = v.0 {
            LOG.lock().unwrap().push(s);
        }
    }
}

pub fn install() {
    let sub = tracing_subscriber::registry()
        .with(SqlLogLayer.with_filter(tracing_subscriber::filter::LevelFilter::DEBUG));
    tracing::subscriber::set_global_default(sub).expect("subscriber");
}

pub fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}
