//! `CORPUS_STATS=1`: the number of statements and the wall time of each step, on stderr as
//! `STAT <step> <statements> <transaction-statements> <ms>` (D1858). Not set: nothing is counted.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

pub struct Stats {
    total: Arc<AtomicU64>,
    tx: Arc<AtomicU64>,
}

pub fn install(db: &loco_orm::prelude::Db) -> Option<Stats> {
    std::env::var_os("CORPUS_STATS")?;
    let total = Arc::new(AtomicU64::new(0));
    let tx = Arc::new(AtomicU64::new(0));
    let (t, x) = (Arc::clone(&total), Arc::clone(&tx));
    let verbose = std::env::var("CORPUS_STATS").is_ok_and(|v| v == "2");
    db.on_statement(move |event| {
        if verbose {
            eprintln!("SQL {}", event.sql().replace('\n', " "));
        }
        let sql = event.sql().trim_start().to_ascii_uppercase();
        t.fetch_add(1, Ordering::Relaxed);
        // Transaction control and schema reflection are not data statements (ActiveRecord names
        // them TRANSACTION and SCHEMA; its SCHEMA ones are not counted at all).
        let control = ["BEGIN", "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE", "END"]
            .iter()
            .any(|p| sql.starts_with(p))
            || sql.contains("SQLITE_MASTER")
            || sql.contains("PRAGMA_")
            || sql.contains("PG_")
            || sql.contains("INFORMATION_SCHEMA");
        if control {
            x.fetch_add(1, Ordering::Relaxed);
        }
    });
    Some(Stats { total, tx })
}

impl Stats {
    pub fn start(&self) -> Instant {
        self.total.store(0, Ordering::Relaxed);
        self.tx.store(0, Ordering::Relaxed);
        Instant::now()
    }

    pub fn report(&self, id: &str, started: Instant) {
        eprintln!(
            "STAT {id} {} {} {:.3}",
            self.total.load(Ordering::Relaxed),
            self.tx.load(Ordering::Relaxed),
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}
