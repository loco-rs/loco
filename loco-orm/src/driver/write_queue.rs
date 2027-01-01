//! The writers of one SQLite file, first come first served.
//!
//! SQLite lets one connection write at a time. A connection that finds the lock taken sleeps and
//! asks again, and whoever asks at the right moment gets it: under steady writes one writer can be
//! passed over for seconds. So the writers of this process take turns before they ask SQLite, and
//! only another process is still waited for by asking (`busy_timeout`).
//!
//! A writer may hold a pooled connection while it waits here, so nobody may wait for a pooled
//! connection while it is their turn.
//!
//! What a statement waited here, or for a connection that writers in the queue have, is taken off the
//! time SQLite may wait for it: in all it waits one `lock_timeout`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::error::{Dialect, Error, Result, TimeoutSource};
use crate::render::lex::{Kind, Lexer};

/// One writer's turn, over when this is dropped.
///
/// It gives the permit back itself instead of holding one: clippy takes whatever holds a permit for
/// a lock guard, and every [`Db`](crate::Db) can reach a transaction that has the turn.
pub struct Turn(Arc<Semaphore>);

impl Turn {
    fn new(permit: OwnedSemaphorePermit) -> Self {
        let gate = Arc::clone(permit.semaphore());
        permit.forget();
        Self(gate)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.add_permits(1);
    }
}

/// The queue of one database file, shared by every pool of the process on that file.
#[derive(Clone)]
pub struct WriteQueue {
    gate: Arc<Semaphore>,
    limit: Duration,
    seats: Arc<Seats>,
}

/// The writers that wait here with a connection of one pool.
#[derive(Default)]
struct Seats {
    count: AtomicUsize,
    /// How long there were any, in microseconds, up to the last time there were none.
    before: AtomicU64,
    /// When the first of them came.
    since: Mutex<Option<Instant>>,
}

impl Seats {
    fn since(&self) -> MutexGuard<'_, Option<Instant>> {
        self.since.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn total(&self) -> Duration {
        let before = Duration::from_micros(self.before.load(Ordering::Acquire));
        if self.count.load(Ordering::Acquire) == 0 {
            return before;
        }
        let since = *self.since();
        before + since.map_or(Duration::ZERO, |since| since.elapsed())
    }
}

/// One writer that waits with a connection.
struct Seat<'a>(&'a Seats);

impl<'a> Seat<'a> {
    fn take(seats: &'a Seats) -> Self {
        let mut since = seats.since();
        if seats.count.fetch_add(1, Ordering::AcqRel) == 0 {
            *since = Some(Instant::now());
        }
        drop(since);
        Self(seats)
    }
}

impl Drop for Seat<'_> {
    fn drop(&mut self) {
        let mut since = self.0.since();
        if self.0.count.fetch_sub(1, Ordering::AcqRel) == 1
            && let Some(since) = since.take()
        {
            let micros = u64::try_from(since.elapsed().as_micros()).unwrap_or(u64::MAX);
            self.0.before.fetch_add(micros, Ordering::AcqRel);
        }
    }
}

impl WriteQueue {
    /// The queue of the file at `path`, whose writers wait up to `limit`.
    pub(super) fn of_file(path: &Path, limit: Duration) -> Self {
        static FILES: OnceLock<Mutex<HashMap<PathBuf, Weak<Semaphore>>>> = OnceLock::new();
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let mut files = FILES
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let gate = files.get(&path).and_then(Weak::upgrade);
        let gate = gate.unwrap_or_else(|| {
            files.retain(|_, gate| gate.strong_count() > 0);
            let gate = Arc::new(Semaphore::new(1));
            files.insert(path, Arc::downgrade(&gate));
            gate
        });
        drop(files);
        Self {
            gate,
            limit,
            seats: Arc::default(),
        }
    }

    /// Whether writers wait here with a connection of this pool.
    pub(super) fn is_seated(&self) -> bool {
        self.seats.count.load(Ordering::Relaxed) > 0
    }

    /// How long writers have waited here with a connection of this pool, since it was opened.
    pub(super) fn seated_for(&self) -> Duration {
        self.seats.total()
    }

    pub(super) const fn limit(&self) -> Duration {
        self.limit
    }

    /// How long SQLite may still wait for the lock, for a statement that `waited` before. `None`: as
    /// long as ever, after a wait too short to matter.
    pub(super) fn left(&self, waited: Duration) -> Option<Duration> {
        (waited > self.limit / 10).then(|| self.limit.saturating_sub(waited))
    }

    /// Wait for a turn, and add the time to `waited`. `seated`: the caller has a connection of the
    /// pool.
    ///
    /// # Errors
    /// The database stayed locked for the whole `lock_timeout`, less what the statement `waited`
    /// before.
    pub(super) async fn turn(&self, waited: &mut Duration, seated: bool) -> Result<Turn> {
        // Free only when nobody waits: a permit let go is handed to the first in the queue.
        if let Ok(permit) = Arc::clone(&self.gate).try_acquire_owned() {
            return Ok(Turn::new(permit));
        }
        // On the heap: a statement that does not wait should not carry the room for it.
        Box::pin(self.wait(waited, seated)).await
    }

    async fn wait(&self, waited: &mut Duration, seated: bool) -> Result<Turn> {
        let _seat = seated.then(|| Seat::take(&self.seats));
        let started = Instant::now();
        let left = self.limit.saturating_sub(*waited);
        let permit = tokio::time::timeout(left, Arc::clone(&self.gate).acquire_owned()).await;
        *waited += started.elapsed();
        match permit {
            Ok(Ok(permit)) => Ok(Turn::new(permit)),
            _ => Err(Error::StatementTimeout {
                by: TimeoutSource::DatabaseLocked { waited: *waited },
            }),
        }
    }
}

/// What a statement does to the write lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Effect {
    /// Nothing, and it starts no snapshot either.
    Nothing,
    Reads,
    /// Takes it for the statement, or for the rest of an open transaction.
    Writes,
    /// Opens a transaction that takes it now.
    BeginsWriting,
    /// Opens a transaction that takes it at its first write.
    Begins,
    /// Ends the transaction.
    Ends,
    /// Opens or ends a transaction in a way that is not followed.
    Unknown,
}

/// `sql` without the comments in front.
fn body(sql: &str) -> &str {
    let mut rest = sql.trim_start();
    loop {
        let after = if let Some(comment) = rest.strip_prefix("/*") {
            comment.split_once("*/")
        } else if let Some(comment) = rest.strip_prefix("--") {
            comment.split_once('\n')
        } else {
            return rest;
        };
        let Some((_, after)) = after else {
            return "";
        };
        rest = after.trim_start();
    }
}

fn words(sql: &str) -> impl Iterator<Item = &str> {
    sql.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
}

fn is(word: &str, any: &[&str]) -> bool {
    any.iter().any(|k| word.eq_ignore_ascii_case(k))
}

/// Whether the statement after the common table expressions of a `WITH` writes.
fn with_writes(sql: &str) -> bool {
    let mut depth = 0_usize;
    let mut outside = String::new();
    for (kind, piece) in Lexer::new(sql, Dialect::Sqlite) {
        match (kind, piece) {
            (Kind::Comment | Kind::Text | Kind::Name, _) => outside.push(' '),
            (_, "(") => {
                depth += 1;
                outside.push(' ');
            }
            (_, ")") => depth = depth.saturating_sub(1),
            _ if depth == 0 => outside.push_str(piece),
            _ => {}
        }
    }
    words(&outside)
        .find(|word| {
            is(
                word,
                &["select", "values", "insert", "update", "delete", "replace"],
            )
        })
        .is_some_and(|word| !is(word, &["select", "values"]))
}

/// `ROLLBACK [TRANSACTION] TO ..`, not counting a comment behind the statement.
fn rolls_back_to_savepoint(sql: &str) -> bool {
    let statement = sql.split("/*").next().unwrap_or_default();
    words(statement).skip(1).take(2).any(|w| is(w, &["to"]))
}

fn effect(sql: &str) -> Effect {
    let sql = body(sql);
    let mut rest = words(sql);
    let first = rest.next().unwrap_or_default();
    if is(first, &["select"]) {
        Effect::Reads
    } else if is(first, &["insert", "update", "delete", "replace"])
        || is(
            first,
            &["create", "alter", "drop", "reindex", "analyze", "vacuum"],
        )
        || (is(first, &["with"]) && with_writes(sql))
    {
        Effect::Writes
    } else if is(first, &["pragma"]) {
        Effect::Nothing
    } else if is(first, &["begin"]) {
        if rest
            .next()
            .is_some_and(|w| is(w, &["immediate", "exclusive"]))
        {
            Effect::BeginsWriting
        } else {
            Effect::Begins
        }
    } else if is(first, &["commit", "end"])
        || (is(first, &["rollback"]) && !rolls_back_to_savepoint(sql))
    {
        Effect::Ends
    } else if is(first, &["savepoint", "attach", "detach"]) {
        Effect::Unknown
    } else {
        Effect::Reads
    }
}

/// Whether `sql` holds several statements of which one may open or end a transaction. The body of a
/// `CREATE TRIGGER` is one statement.
fn mixes_transactions(sql: &str) -> bool {
    let sql = sql.trim_end().trim_end_matches(';');
    sql.contains(';')
        && !words(body(sql)).next().is_some_and(|w| is(w, &["create"]))
        && words(sql).any(|w| {
            is(
                w,
                &["begin", "commit", "end", "rollback", "savepoint", "release"],
            )
        })
}

/// Whether `sql`, run outside a transaction, writes.
pub(super) fn writes(sql: &str) -> bool {
    effect(sql) == Effect::Writes && !mixes_transactions(sql)
}

/// The milliseconds of a `PRAGMA busy_timeout = ..`.
fn busy_timeout(sql: &str) -> Option<Duration> {
    let mut words = words(body(sql));
    (is(words.next()?, &["pragma"]) && is(words.next()?, &["busy_timeout"])).then_some(())?;
    words.next()?.parse().ok().map(Duration::from_millis)
}

/// Where a connection stands in the queue.
#[derive(Default)]
enum Place {
    /// No transaction is open: each write waits for a turn of its own.
    #[default]
    Outside,
    /// A transaction is open and has run nothing yet.
    Fresh,
    /// A transaction has the turn until it ends.
    Turn(#[allow(dead_code, reason = "held for its drop")] Turn),
    /// A transaction that has read, or one that is not followed. What it holds may be what the writer
    /// whose turn it is waits for, so it does not wait here but asks SQLite, as it would alone.
    Apart,
}

/// The place in the queue of one leased connection.
#[derive(Default)]
pub struct Writer {
    queue: Option<WriteQueue>,
    place: Place,
    /// What the `BEGIN` to come waited for this connection while writers in the queue had them all.
    waited: Duration,
}

/// What [`Writer::join`] found out about a statement, for [`Writer::ran`].
#[derive(Default)]
#[must_use]
pub(super) struct Joined {
    /// A turn for this statement alone.
    #[allow(dead_code, reason = "held for its drop")]
    turn: Option<Turn>,
    begins: bool,
    ends: bool,
    /// See [`WriteQueue::left`].
    pub(super) left: Option<Duration>,
}

impl Writer {
    pub(super) const fn new(queue: Option<WriteQueue>, waited: Duration) -> Self {
        Self {
            queue,
            place: Place::Outside,
            waited,
        }
    }

    /// How long a statement waits for the lock in all.
    pub(super) fn limit(&self) -> Duration {
        self.queue
            .as_ref()
            .map_or(Duration::ZERO, WriteQueue::limit)
    }

    /// Before `sql` runs on the connection: wait for a turn if it needs one.
    ///
    /// # Errors
    /// The database stayed locked for the whole `lock_timeout`.
    pub(super) async fn join(&mut self, sql: &str) -> Result<Joined> {
        let mut joined = Joined::default();
        let Some(queue) = &mut self.queue else {
            return Ok(joined);
        };
        if mixes_transactions(sql) {
            self.place = Place::Apart;
            return Ok(joined);
        }
        let mut waited = Duration::ZERO;
        match (effect(sql), &self.place) {
            (Effect::Writes, Place::Outside) => {
                joined.turn = Some(queue.turn(&mut waited, true).await?);
            }
            (Effect::Writes, Place::Fresh) => {
                self.place = Place::Turn(queue.turn(&mut waited, true).await?);
            }
            (Effect::Reads, Place::Fresh) | (Effect::Unknown, Place::Fresh | Place::Outside) => {
                self.place = Place::Apart;
            }
            (Effect::BeginsWriting, Place::Outside) => {
                waited = std::mem::take(&mut self.waited);
                self.place = Place::Turn(queue.turn(&mut waited, true).await?);
                joined.begins = true;
            }
            (Effect::Begins, Place::Outside) => {
                self.place = Place::Fresh;
                joined.begins = true;
            }
            (Effect::Ends, _) => joined.ends = true,
            (Effect::Nothing, _) => {
                if let Some(limit) = busy_timeout(sql) {
                    queue.limit = limit;
                }
            }
            _ => {}
        }
        joined.left = queue.left(waited);
        Ok(joined)
    }

    /// After the statement of `joined` ran.
    pub(super) fn ran(&mut self, joined: &Joined, succeeded: bool) {
        if (joined.begins && !succeeded) || (joined.ends && succeeded) {
            self.place = Place::Outside;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_statement_is_read_by_what_it_does_to_the_write_lock() {
        for (sql, expected) in [
            ("SELECT 1", Effect::Reads),
            ("  insert into t values (1)", Effect::Writes),
            ("/* app:blog */ UPDATE t SET a = 1", Effect::Writes),
            ("-- app\nINSERT INTO t VALUES (1)", Effect::Writes),
            ("WITH x AS (SELECT 1) SELECT 'delete' FROM x", Effect::Reads),
            ("WITH x AS (SELECT ')') SELECT * FROM x", Effect::Reads),
            ("WITH x AS (SELECT 1) DELETE FROM t", Effect::Writes),
            ("BEGIN", Effect::Begins),
            ("BEGIN IMMEDIATE /* app:blog */", Effect::BeginsWriting),
            ("begin exclusive", Effect::BeginsWriting),
            ("SAVEPOINT a", Effect::Unknown),
            ("RELEASE SAVEPOINT a", Effect::Reads),
            ("ROLLBACK TO SAVEPOINT a", Effect::Reads),
            ("ROLLBACK TRANSACTION TO a", Effect::Reads),
            ("ROLLBACK /* app:to-do */", Effect::Ends),
            ("COMMIT", Effect::Ends),
            ("PRAGMA foreign_keys = ON", Effect::Nothing),
        ] {
            assert_eq!(effect(sql), expected, "{sql}");
            assert_eq!(writes(sql), expected == Effect::Writes, "{sql}");
        }
    }

    #[test]
    fn several_statements_in_one_text_are_not_followed() {
        assert!(mixes_transactions("BEGIN IMMEDIATE; DELETE FROM t; COMMIT"));
        assert!(!mixes_transactions("BEGIN IMMEDIATE;"));
        assert!(!mixes_transactions("DELETE FROM t; DELETE FROM u;"));
        assert!(!mixes_transactions(
            "CREATE TRIGGER a AFTER INSERT ON t BEGIN DELETE FROM u; END"
        ));
    }

    #[tokio::test]
    async fn a_writer_that_waits_with_a_connection_is_seen_until_its_turn() {
        let queue = WriteQueue {
            gate: Arc::new(Semaphore::new(1)),
            seats: Arc::default(),
            limit: Duration::from_secs(60),
        };
        for seated in [true, false] {
            let turn = queue.turn(&mut Duration::default(), seated).await.unwrap();
            assert!(!queue.is_seated());
            let mut waited = Duration::ZERO;
            let writer = queue.turn(&mut waited, seated);
            let watch = async {
                tokio::task::yield_now().await;
                assert_eq!(queue.is_seated(), seated);
                drop(turn);
            };
            let (next, ()) = tokio::join!(writer, watch);
            assert!(!queue.is_seated());
            drop(next.unwrap());
        }
    }

    #[tokio::test]
    async fn a_connection_keeps_its_turn_for_a_transaction_that_writes() {
        let queue = WriteQueue {
            gate: Arc::new(Semaphore::new(1)),
            seats: Arc::default(),
            limit: Duration::from_millis(20),
        };
        let free = || queue.gate.available_permits() == 1;
        let run = async |writer: &mut Writer, sql: &str, succeeds: bool| {
            let joined = writer.join(sql).await.unwrap();
            let held = !free();
            writer.ran(&joined, succeeds);
            drop(joined);
            (held, !free())
        };
        let mut w = Writer::new(Some(queue.clone()), Duration::ZERO);
        assert_eq!(run(&mut w, "INSERT INTO t", true).await, (true, false));
        assert_eq!(run(&mut w, "BEGIN IMMEDIATE", false).await, (true, false));
        for (begin, held) in [("BEGIN IMMEDIATE", true), ("BEGIN", false)] {
            assert_eq!(run(&mut w, begin, true).await.1, held, "{begin}");
            assert!(run(&mut w, "INSERT INTO t", false).await.1);
            assert!(run(&mut w, "SELECT 1", true).await.1);
            assert!(run(&mut w, "SAVEPOINT a", true).await.1);
            assert!(run(&mut w, "COMMIT", false).await.1);
            assert!(!run(&mut w, "ROLLBACK", true).await.1);
        }
        // It may be in the way of the writer it would wait for.
        for before in ["SELECT 1", "SAVEPOINT a"] {
            run(&mut w, "BEGIN", true).await;
            run(&mut w, before, true).await;
            assert_eq!(run(&mut w, "INSERT INTO t", true).await, (false, false));
            run(&mut w, "COMMIT", true).await;
        }
        let turn = queue.turn(&mut Duration::default(), false).await.unwrap();
        let started = Instant::now();
        run(&mut w, "PRAGMA busy_timeout = 90", true).await;
        assert!(w.join("INSERT INTO t").await.is_err());
        assert!(started.elapsed() >= Duration::from_millis(90));
        drop(turn);
    }
}
