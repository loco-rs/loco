//! Records built while their rows arrive.
//!
//! The driver keeps the network buffers a row was read from for as long as the row lives, and they
//! take more room than the record. A long read therefore hands its rows over in batches, and each
//! batch is freed once its records are built.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::ast::Statement;
use crate::driver::Row;
use crate::error::Result;
use crate::exec::Executor;
use crate::names::Names;

/// A read of at most this many rows is handed over whole.
pub const BATCH: usize = 128;

/// Takes the rows of a statement while it runs.
trait Receive: Send + Sync {
    fn restart(&self);
    fn take(&self, rows: &mut Vec<Row>);
    fn taken(&self) -> usize;
}

/// Where the driver leaves full batches; what follows the last one is returned as usual.
#[derive(Clone)]
pub struct Receiver(Arc<dyn Receive>);

impl std::fmt::Debug for Receiver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Receiver")
    }
}

impl PartialEq for Receiver {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Receiver {
    /// The statement is sent, perhaps again: forget what an earlier attempt read.
    pub(crate) fn restart(&self) {
        self.0.restart();
    }

    /// Build the records of `rows` and leave it empty.
    pub(crate) fn take(&self, rows: &mut Vec<Row>) {
        self.0.take(rows);
    }

    /// The rows taken so far.
    pub(crate) fn taken(&self) -> usize {
        self.0.taken()
    }
}

struct Records<T, F>(Mutex<State<T, F>>);

struct State<T, F> {
    decode: F,
    names: Names,
    records: Result<Vec<T>>,
    taken: usize,
}

impl<T, F> Records<T, F> {
    fn state(&self) -> MutexGuard<'_, State<T, F>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: Send, F: FnMut(Row) -> Result<T> + Send> Receive for Records<T, F> {
    fn restart(&self) {
        let mut state = self.state();
        state.records = Ok(Vec::new());
        state.names.restart();
        state.taken = 0;
    }

    fn take(&self, rows: &mut Vec<Row>) {
        let mut state = self.state();
        let State {
            decode,
            names,
            records,
            taken,
        } = &mut *state;
        *taken += rows.len();
        // After a row that cannot be read the rest is only counted.
        if let Ok(built) = records
            && let Err(error) = build(built, rows.drain(..), names, decode)
        {
            *records = Err(error);
        }
        drop(state);
        rows.clear();
    }

    fn taken(&self) -> usize {
        self.state().taken
    }
}

/// Append the record of each row, freeing the row before the next one is read.
fn build<T>(
    records: &mut Vec<T>,
    rows: impl ExactSizeIterator<Item = Row>,
    names: &mut Names,
    decode: &mut impl FnMut(Row) -> Result<T>,
) -> Result<()> {
    records.reserve(rows.len());
    for row in rows {
        records.push(decode(names.row(row)?)?);
    }
    Ok(())
}

/// Run `statement` and build a record from each row. `most` is the number of rows it can return,
/// when that is known; `names` the columns the rows are read by.
pub async fn records<T, E, F>(
    mut statement: Statement,
    most: Option<u64>,
    mut names: Names,
    db: &E,
    mut decode: F,
) -> Result<Vec<T>>
where
    T: Send + 'static,
    E: Executor,
    F: FnMut(Row) -> Result<T> + Send + 'static,
{
    if most.is_some_and(|most| most <= BATCH as u64) {
        let rows = db.__fetch(statement).await?;
        let mut records = Vec::new();
        build(&mut records, rows.into_iter(), &mut names, &mut decode)?;
        return Ok(records);
    }
    let records = Arc::new(Records(Mutex::new(State {
        decode,
        names,
        records: Ok(Vec::new()),
        taken: 0,
    })));
    statement.receiver = Some(Receiver(Arc::clone(&records) as Arc<dyn Receive>));
    let mut rest = db.__fetch(statement).await?;
    records.take(&mut rest);
    let mut state = records.state();
    std::mem::replace(&mut state.records, Ok(Vec::new()))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr,
    reason = "test code"
)]
mod tests {
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::{records, BATCH};
    use crate::ast::Statement;
    use crate::driver::Row;
    use crate::error::{Error, Result};
    use crate::exec::{Db, Executor};
    use crate::names::Names;

    const ROWS: i64 = 1000;

    fn numbers(to: i64) -> Statement {
        Statement::new(
            format!(
                "WITH RECURSIVE t(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM t WHERE n < {to}) SELECT n FROM t"
            ),
            Vec::new(),
        )
    }

    fn number(row: &Row) -> Result<i64> {
        // An `integer` on PostgreSQL.
        row.get_i64(0)
            .or_else(|_| row.get_i32(0).map(|n| n.map(i64::from)))?
            .ok_or_else(|| Error::decode(0, "NULL"))
    }

    async fn databases() -> Vec<Db> {
        let mut all = vec![Db::connect("sqlite::memory:").await.unwrap()];
        match std::env::var("ORM_PG_URL") {
            Ok(url) => all.push(Db::connect(&url).await.unwrap()),
            Err(_) => eprintln!("skipped on PostgreSQL: ORM_PG_URL is not set"),
        }
        all
    }

    /// Read `ROWS` numbers on `db`: the records, how many were built before the statement was
    /// over, and the rows its event told.
    async fn read<E: Executor>(
        db: &Db,
        on: &E,
        statement: Statement,
        most: Option<u64>,
    ) -> (Result<Vec<i64>>, usize, u64) {
        let over = Arc::new(AtomicU64::new(0));
        let told = Arc::clone(&over);
        db.on_statement(move |event| {
            if let Some(rows) = event.rows_returned() {
                told.store(rows, Ordering::SeqCst);
            }
        });
        let early = Arc::new(AtomicUsize::new(0));
        let (seen, count) = (Arc::clone(&over), Arc::clone(&early));
        let out = records(statement, most, Names::listed(), on, move |row| {
            if seen.load(Ordering::SeqCst) == 0 {
                count.fetch_add(1, Ordering::SeqCst);
            }
            number(&row)
        })
        .await;
        (
            out,
            early.load(Ordering::SeqCst),
            over.load(Ordering::SeqCst),
        )
    }

    #[tokio::test]
    async fn a_long_read_builds_its_records_while_rows_arrive() {
        for db in databases().await {
            let tx = db.begin().await.unwrap();
            let (out, early, told) = read(&db, &tx, numbers(ROWS), None).await;
            assert_eq!(out.unwrap(), (1..=ROWS).collect::<Vec<_>>());
            assert_eq!(early, ROWS as usize / BATCH * BATCH);
            assert_eq!(told, ROWS as u64);
            tx.rollback().await.unwrap();
        }
    }

    /// The last full batch is returned, not taken: nothing follows it.
    #[tokio::test]
    async fn a_short_read_is_handed_over_whole() {
        for db in databases().await {
            let tx = db.begin().await.unwrap();
            for (most, rows) in [(None, 0), (None, 1), (None, BATCH), (Some(5), 5)] {
                let statement = if rows == 0 {
                    Statement::new("SELECT 1 WHERE 1 = 0", Vec::new())
                } else {
                    numbers(rows as i64)
                };
                let (out, early, _) = read(&db, &tx, statement, most).await;
                assert_eq!((out.unwrap().len(), early), (rows, 0));
            }
            tx.rollback().await.unwrap();
        }
    }

    /// A row that cannot be read fails the read, not the connection or the count.
    #[tokio::test]
    async fn the_first_unreadable_row_is_the_error() {
        for db in databases().await {
            let tx = db.begin().await.unwrap();
            let out = records(
                numbers(ROWS),
                None,
                Names::listed(),
                &tx,
                |row| match number(&row)? {
                    n if n >= 200 => Err(Error::decode(0, format!("row {n}"))),
                    n => Ok(n),
                },
            )
            .await;
            assert!(out.unwrap_err().to_string().contains("row 200"));
            let (out, ..) = read(&db, &tx, numbers(3), None).await;
            assert_eq!(out.unwrap(), [1, 2, 3]);
            tx.rollback().await.unwrap();
        }
    }

    /// The query cache keeps rows, so it is given all of them.
    #[tokio::test]
    async fn a_cached_read_answers_the_same_twice() {
        for db in databases().await {
            let answers = db
                .cached(async |db| {
                    let mut answers = Vec::new();
                    for _ in 0..2 {
                        let out =
                            records(numbers(ROWS), None, Names::listed(), db, |row| number(&row))
                                .await;
                        answers.push(out.unwrap().len());
                    }
                    answers.push(usize::try_from(db.stats().hits).unwrap());
                    answers
                })
                .await;
            assert_eq!(answers, [ROWS as usize, ROWS as usize, 1]);
        }
    }
}
