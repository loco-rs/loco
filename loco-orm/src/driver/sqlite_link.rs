//! A pooled SQLite connection, and the statements of a transaction on it.
//!
//! sqlx steps the statements of a connection on a thread of its own, its worker, and each of them
//! pays for the way there and back. A transaction on a file whose commits do not wait for the disk
//! runs its short statements on the thread of the caller instead ([`Attached`]), on the same
//! connection. Whatever may take long, or meets a lock, goes to the worker, and so does the rest of
//! that transaction.

use super::sqlite::{direct_params, failed, Kept};
use crate::ast::Statement;
use crate::{Error, Result};
use loco_orm_sqlite_ffi::direct::{Attached, Failure, Rows};
use sqlx::error::ErrorKind;
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

/// Every statement of a transaction goes to the worker. For tests, which compare the two.
static WORKER_ONLY: AtomicBool = AtomicBool::new(cfg!(loco_orm_sqlite_worker));

pub fn transactions_on_worker(only: bool) {
    WORKER_ONLY.store(only, Ordering::Relaxed);
}

/// See [`SqliteLink::apart`].
const MOST_APART: u8 = 15;

#[allow(
    clippy::struct_excessive_bools,
    reason = "three facts that do not follow from each other"
)]
pub struct SqliteLink {
    direct: Option<Attached>,
    /// The worker rests and the calling thread has the connection.
    held: bool,
    /// A transaction was begun and not yet ended by its caller.
    open: bool,
    /// The transaction may be over: the worker failed a statement of it, was not waited for, or ran
    /// a text that can end one.
    doubt: bool,
    /// How many transactions go to the worker from their start before the next is tried here, and
    /// how many of them are left. Taking over for a transaction the worker ends is work for nothing,
    /// and those that come to one connection are often alike.
    apart: u8,
    left: u8,
    /// SQLite waits less for a lock than it was told to when the connection was opened.
    hurried: bool,
    pub(super) conn: crate::hidden::Hidden<sqlx::SqliteConnection>,
}

impl SqliteLink {
    pub fn new(conn: sqlx::SqliteConnection) -> Self {
        Self {
            direct: None,
            held: false,
            open: false,
            doubt: false,
            apart: 0,
            left: 0,
            hurried: false,
            conn: crate::hidden::Hidden::new(conn),
        }
    }

    /// A transaction is about to begin: take the connection over from the worker, if it can be.
    pub(super) async fn attach(&mut self) {
        self.open = true;
        self.doubt = false;
        let worker_only = WORKER_ONLY.load(Ordering::Relaxed);
        if self.held && !worker_only {
            return;
        }
        if self.left > 0 {
            self.left -= 1;
            return;
        }
        if self.direct.is_none() {
            let token = sqlx::query_scalar("SELECT loco_orm_interrupt_token()");
            let Ok(token) = token.fetch_one(&mut **self).await else {
                return;
            };
            self.direct = Attached::new(token);
        }
        if !worker_only && self.settle().await {
            self.held = self.direct.as_mut().is_some_and(Attached::hold);
        }
    }

    /// From now on SQLite waits `left` for a lock, or `limit` again if that is `None`.
    pub(super) async fn hurry(
        &mut self,
        left: Option<std::time::Duration>,
        limit: std::time::Duration,
    ) -> Result<()> {
        if left.is_none() && !self.hurried {
            return Ok(());
        }
        // On the heap: a statement that did not wait should not carry the room for it.
        Box::pin(async {
            // A caller that goes away here leaves it to be set again.
            self.hurried = true;
            let ms = i32::try_from(left.unwrap_or(limit).as_millis()).unwrap_or(i32::MAX);
            let set = sqlx::raw_sql(sqlx::AssertSqlSafe(format!("PRAGMA busy_timeout = {ms}")));
            set.execute(&mut **self)
                .await
                .map_err(|e| super::translate(e, crate::Dialect::Sqlite))?;
            self.hurried = left.is_some();
            Ok(())
        })
        .await
    }

    /// Wait until the worker has nothing to do: it resets a statement after its last answer.
    async fn settle(&mut self) -> bool {
        let rests = sqlx::Connection::ping(&mut *self.conn).await.is_ok();
        self.doubt = !rests;
        rests
    }

    /// The worker answered a statement of the transaction. One that read or wrote leaves it open;
    /// any other text may have been a `COMMIT`.
    pub(super) fn answered(&mut self, sql: &str, ok: bool) {
        let plain = ["select", "insert", "update", "delete", "with"];
        self.doubt = !(ok && starts(sql, &plain) && !sql.contains(';'));
    }

    /// Why the transaction is gone, if SQLite has rolled it back. A statement that ran now would
    /// be stored alone.
    async fn gone(&mut self) -> Option<sqlx::Error> {
        if !self.open || !(self.held || self.doubt) {
            return None;
        }
        // Asking is safe only while the worker rests. It stays in doubt if the caller goes away.
        if !self.held && !self.settle().await {
            return None;
        }
        let gone = self.ended();
        // The next statement is to ask again.
        self.doubt = gone.is_some();
        gone
    }

    fn ended(&self) -> Option<sqlx::Error> {
        self.direct.as_ref()?.ended().map(refused)
    }

    /// Run a statement of the transaction on this thread; no rows for one like `SAVEPOINT`.
    /// `None`: it is for the worker, and the transaction is open.
    pub(super) async fn run(&mut self, statement: &Statement) -> Option<Result<Option<Rows>>> {
        let sql = statement.sql.as_str();
        let begins = starts(sql, &["begin"]);
        if !begins && let Some(gone) = self.gone().await {
            return Some(Err(fail(gone, statement)));
        }
        if self.held && starts(sql, &["savepoint", "release", "rollback to"]) {
            return self
                .control(sql)
                .map(|done| done.map(|()| None).map_err(|e| fail(e, statement)));
        }
        if !self.held || begins {
            return None;
        }
        if let Some(params) = direct_params(&statement.binds)
            && let Some(rows) = self.direct.as_mut()?.query(sql, &params)
        {
            return Some(Ok(Some(rows)));
        }
        self.apart = (self.apart * 2 + 1).min(MOST_APART);
        self.left = self.apart;
        self.ended().map(|gone| Err(fail(gone, statement)))
    }

    /// Run a `BEGIN`, `COMMIT` or the like on this thread. `None`: it is for the worker.
    fn control(&mut self, sql: &str) -> Option<Result<(), sqlx::Error>> {
        match self.direct.as_mut()?.control(sql) {
            Ok(true) => Some(Ok(())),
            Ok(false) if starts(sql, &["begin"]) => None,
            Ok(false) => self.ended().map(Err),
            Err(failure) => Some(Err(refused(failure))),
        }
    }
}

impl super::Raw for SqliteLink {
    async fn raw_sql(&mut self, sql: super::ControlText) -> Result<(), sqlx::Error> {
        let rolls_back = starts(&sql, &["rollback"]);
        let ends = rolls_back || starts(&sql, &["commit"]);
        if ends && let Some(gone) = self.gone().await {
            // Rolled back is what a `ROLLBACK` asks for.
            self.open = !rolls_back;
            return if rolls_back { Ok(()) } else { Err(gone) };
        }
        let here = if self.held { self.control(&sql) } else { None };
        let out = if let Some(out) = here {
            out
        } else {
            let sent = sqlx::raw_sql(super::statement_text(&*sql)?).execute(&mut **self);
            let out = sent.await.map(|_| ());
            self.doubt = out.is_err();
            out
        };
        if ends && out.is_ok() {
            self.open = false;
            if self.held {
                self.apart = 0;
            }
        }
        out
    }
}

impl std::ops::Deref for SqliteLink {
    type Target = sqlx::SqliteConnection;
    fn deref(&self) -> &sqlx::SqliteConnection {
        &self.conn
    }
}

/// For a statement of the worker, which has the connection from here on.
impl std::ops::DerefMut for SqliteLink {
    fn deref_mut(&mut self) -> &mut sqlx::SqliteConnection {
        if std::mem::take(&mut self.held)
            && let Some(direct) = &mut self.direct
        {
            direct.release();
        }
        self.doubt = true;
        &mut self.conn
    }
}

fn starts(sql: &str, words: &[&str]) -> bool {
    let sql = sql.trim_start();
    words.iter().any(|word| {
        let head = sql.get(..word.len());
        head.is_some_and(|head| head.eq_ignore_ascii_case(word))
    })
}

fn fail(error: sqlx::Error, statement: &Statement) -> Error {
    let sql = statement.sql.shared();
    let read = super::is_read(&statement.sql);
    failed(
        error,
        &sql,
        &Kept::of(&statement.binds),
        read,
        std::time::Instant::now(),
    )
}

fn refused(failure: Failure) -> sqlx::Error {
    sqlx::Error::Database(Box::new(Refused(failure)))
}

/// What sqlx makes of a failure of its worker, for one of the calling thread.
#[derive(Debug)]
struct Refused(Failure);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "(code: {}) {}", self.0.code, self.0.message)
    }
}

impl std::error::Error for Refused {}

impl sqlx::error::DatabaseError for Refused {
    fn message(&self) -> &str {
        &self.0.message
    }

    fn code(&self) -> Option<Cow<'_, str>> {
        Some(self.0.code.to_string().into())
    }

    fn as_error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
        self
    }

    fn as_error_mut(&mut self) -> &mut (dyn std::error::Error + Send + Sync + 'static) {
        self
    }

    fn into_error(self: Box<Self>) -> Box<dyn std::error::Error + Send + Sync + 'static> {
        self
    }

    /// By the extended codes of `SQLITE_CONSTRAINT`.
    fn kind(&self) -> ErrorKind {
        match self.0.code {
            2067 | 1555 => ErrorKind::UniqueViolation,
            787 => ErrorKind::ForeignKeyViolation,
            1299 => ErrorKind::NotNullViolation,
            275 => ErrorKind::CheckViolation,
            _ => ErrorKind::Other,
        }
    }
}
