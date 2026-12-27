pub mod models;
pub mod scenario;
pub mod schema;

use std::sync::{Arc, Mutex};

use diesel::connection::{Instrumentation, InstrumentationEvent};

/// Collects every statement diesel starts on a connection
/// (`Connection::set_instrumentation`, StartQuery event).
#[derive(Clone, Default)]
pub struct SqlLog(pub Arc<Mutex<Vec<String>>>);

impl SqlLog {
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().expect("log poisoned"))
    }
    pub fn instrumentation(&self) -> impl Instrumentation {
        let log = self.0.clone();
        move |event: InstrumentationEvent<'_>| {
            if let InstrumentationEvent::StartQuery { query, .. } = event {
                log.lock().expect("log poisoned").push(query.to_string());
            }
        }
    }
}
