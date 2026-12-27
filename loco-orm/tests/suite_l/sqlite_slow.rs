//! Statements that take long on a SQLite file: the runtime's thread is free meanwhile, so a timeout
//! ends the wait and other tasks go on. Every test here has one thread for all of it.
#![cfg(feature = "sqlite")]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

/// A view: numbers that are found at once, then one that takes seconds.
#[model(table_name = "late_rows")]
pub struct Late {
    pub id: i64,
}

/// As `late_rows`, but the last one takes a part of a second.
#[model(table_name = "later_rows")]
pub struct Later {
    pub id: i64,
}

#[model(table_name = "slow_saves")]
pub struct Save {
    pub id: Id<Save>,
    pub title: String,
}

const QUICK: i64 = 5_000;
const SECONDS: i64 = 10_000_000;
const MOMENT: i64 = 1_000_000;

async fn open(tag: &str) -> (scratch::Scratch, Db) {
    let path = scratch::path(format!("loco-orm-slow-{tag}-{}.db", std::process::id()));
    let options = ConnectOptions::new(format!("sqlite://{}", path.display())).max_connections(2);
    let db = Db::connect_with(options).await.unwrap();
    for (view, last) in [("late_rows", SECONDS), ("later_rows", MOMENT)] {
        run(
            &db,
            &format!(
                "CREATE VIEW {view} AS WITH RECURSIVE n(i) AS \
                 (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {last}) \
                 SELECT i AS id FROM n WHERE i <= {QUICK} OR i = {last}"
            ),
        )
        .await;
    }
    (path, db)
}

async fn run(db: &Db, sql: &str) {
    raw::execute(sql).run().on(db).await.unwrap();
}

/// Another task of the runtime, which notes the longest time it was kept waiting.
struct Pulse {
    longest: Arc<Mutex<(Duration, Instant)>>,
    task: tokio::task::JoinHandle<()>,
}

impl Pulse {
    fn start() -> Self {
        let longest = Arc::new(Mutex::new((Duration::ZERO, Instant::now())));
        let seen = Arc::clone(&longest);
        let task = tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(2)).await;
                let mut seen = seen.lock().unwrap();
                *seen = (seen.1.elapsed().max(seen.0), Instant::now());
            }
        });
        Self { longest, task }
    }

    /// Fails when the thread was held for long at any time up to now.
    fn check(self) {
        self.task.abort();
        let (longest, last) = *self.longest.lock().unwrap();
        let longest = longest.max(last.elapsed());
        assert!(
            longest < Duration::from_millis(400),
            "the runtime's thread was held for {longest:?}"
        );
    }
}

/// Wait 300 ms for `work`, which takes longer.
async fn give_up<T>(work: impl IntoFuture<Output = T>) {
    let begun = Instant::now();
    let done = tokio::time::timeout(Duration::from_millis(300), work).await;
    assert!(done.is_err(), "done after {:?}", begun.elapsed());
    let took = begun.elapsed();
    assert!(took < Duration::from_secs(1), "gave up after {took:?}");
}

#[tokio::test]
async fn a_slow_read_ends_with_its_timeout() {
    let (_guard, db) = open("read").await;
    let pulse = Pulse::start();
    // No row to stop at, and many rows before the slow one.
    give_up(Late::query().sum(Late::id).on(&db)).await;
    give_up(Late::query().all().on(&db)).await;
    give_up(Late::query().filter(Late::id.gt(QUICK)).first().on(&db)).await;
    pulse.check();
    // Nothing is left behind: both connections answer.
    for _ in 0..4 {
        assert_eq!(Late::query().limit(3).all().on(&db).await.unwrap().len(), 3);
    }
}

#[tokio::test]
async fn a_slow_read_answers_as_a_short_one_does() {
    let (_guard, db) = open("answers").await;
    let pulse = Pulse::start();
    for _ in 0..3 {
        let sum = Later::query().sum(Later::id).on(&db).await.unwrap();
        assert_eq!(sum, Some(QUICK * (QUICK + 1) / 2 + MOMENT));
        let ids: Vec<i64> = Later::query()
            .all()
            .on(&db)
            .await
            .unwrap()
            .iter()
            .map(|row| row.id)
            .collect();
        assert!(ids.iter().copied().eq((1..=QUICK).chain([MOMENT])));
    }
    pulse.check();
}

#[tokio::test]
async fn a_slow_stream_ends_with_its_timeout() {
    let (_guard, db) = open("stream").await;
    let pulse = Pulse::start();
    // Slow from the start.
    give_up(async {
        let slow = Late::query().filter(Late::id.gt(QUICK));
        slow.stream().on(&db).await.unwrap().next().await.unwrap()
    })
    .await;
    // Slow after rows were handed out.
    let mut stream = Late::query().stream().on(&db).await.unwrap();
    for id in 1..=1_024 {
        assert_eq!(stream.next().await.unwrap().unwrap().id, id);
    }
    give_up(async { while stream.next().await.unwrap().is_some() {} }).await;
    drop(stream);
    pulse.check();
    for _ in 0..4 {
        let mut stream = Late::query().stream().on(&db).await.unwrap();
        assert_eq!(stream.next().await.unwrap().unwrap().id, 1);
    }
}

/// A caller may stop waiting for a row and ask again: no row is lost.
#[tokio::test]
async fn a_slow_stream_goes_on_after_a_timeout() {
    let (_guard, db) = open("goes-on").await;
    let pulse = Pulse::start();
    let mut stream = Later::query().stream().on(&db).await.unwrap();
    let (mut ids, mut timeouts) = (Vec::new(), 0);
    loop {
        match tokio::time::timeout(Duration::from_millis(5), stream.next()).await {
            Ok(row) => match row.unwrap() {
                Some(row) => ids.push(row.id),
                None => break,
            },
            Err(_) => timeouts += 1,
        }
    }
    assert!(timeouts > 0);
    assert!(ids.into_iter().eq((1..=QUICK).chain([MOMENT])));
    pulse.check();
}

/// The save is tried, given up for its time and sent again elsewhere: its row, and what its trigger
/// writes, are stored once.
#[tokio::test]
async fn a_slow_save_is_stored_once() {
    let (_guard, db) = open("save").await;
    run(
        &db,
        "CREATE TABLE slow_saves (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
    )
    .await;
    run(
        &db,
        "CREATE TABLE saved (id INTEGER PRIMARY KEY AUTOINCREMENT, save_id INTEGER, n INTEGER)",
    )
    .await;
    run(
        &db,
        "CREATE TRIGGER note AFTER INSERT ON slow_saves BEGIN \
         INSERT INTO saved (save_id) VALUES (new.id); \
         INSERT INTO saved (save_id, n) SELECT new.id, sum(id) FROM late_rows; END",
    )
    .await;
    let pulse = Pulse::start();
    for id in 1..=2 {
        let save = Save::new()
            .set(Save::title, "slow")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(save.id, Id::new(id));
    }
    pulse.check();
    assert_eq!(Save::query().count().on(&db).await.unwrap(), 2);
    let notes: Vec<(i64, i64, Option<i64>)> =
        raw::query("SELECT id, save_id, n FROM saved ORDER BY id")
            .all()
            .on(&db)
            .await
            .unwrap();
    let sum = Some(QUICK * (QUICK + 1) / 2 + SECONDS);
    assert_eq!(
        notes,
        [(1, 1, None), (2, 1, sum), (3, 2, None), (4, 2, sum)]
    );
}
