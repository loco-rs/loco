//! Statements of a transaction on the calling thread, on a connection that sqlx opened.
//!
//! sqlx steps every statement on a worker thread of the connection, and a transaction pays that
//! round trip for each of its statements. An [`Attached`] uses the same `sqlite3*` from the thread
//! of the caller while the worker rests. It is one connection, so its transaction, its savepoints
//! and what it has not committed yet are the same whichever thread runs the next statement.

use super::{c_str, ffi, watch, Failure, Fallback, Param, ReadConn, Rows, Watch, SKIPPED};
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::sync::{Arc, Mutex, PoisonError};

/// The statements prepared here, until the connection closes.
type Shared = Mutex<Option<ReadConn>>;

/// A connection of sqlx, used from the calling thread between [`Attached::hold`] and
/// [`Attached::release`].
pub struct Attached {
    conn: Arc<Shared>,
    /// The `busy_timeout` the worker waits with, kept while the connection is held.
    busy_ms: c_int,
}

/// Instructions that write one row each: a longer program is a bulk insert.
const WRITES: usize = 400;

/// Called as the connection closes, before SQLite looks for statements that are left.
///
/// # Safety
/// Only SQLite may call it, once, as [`Attached::new`] set it up: `conn` is from `Arc::into_raw`.
unsafe extern "C" fn on_close(
    _: c_uint,
    conn: *mut c_void,
    _: *mut c_void,
    _: *mut c_void,
) -> c_int {
    // SAFETY: this function's contract.
    let conn = unsafe { Arc::from_raw(conn.cast::<Shared>()) };
    let closed = conn.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(closed);
    0
}

impl Attached {
    /// Attach to the open connection with this token ([`crate::interrupt::TOKEN_FUNCTION`]).
    /// `None` when it is closed.
    ///
    /// The caller keeps the threads apart: everything here is called only while the worker of
    /// the connection has answered its last command and was sent no other, and what the one
    /// thread did happens before what the other does (a round trip to the worker sees to it).
    #[must_use]
    pub fn new(token: i64) -> Option<Self> {
        crate::interrupt::with_open(token, |db| {
            let conn = Arc::new(Mutex::new(Some(ReadConn::attached(db))));
            let arg = Arc::into_raw(Arc::clone(&conn)).cast_mut().cast::<c_void>();
            // SAFETY: `db` is open for the whole call. The callback matches SQLite's signature,
            // and `arg` is the `Arc` it takes back when the connection closes. Neither sqlx nor
            // this crate traces a connection otherwise.
            unsafe {
                ffi::sqlite3_trace_v2(db, ffi::SQLITE_TRACE_CLOSE, Some(on_close), arg);
            }
            Self { conn, busy_ms: 0 }
        })
    }

    fn with<T>(&self, work: impl FnOnce(&mut ReadConn) -> T) -> Option<T> {
        // Never contended: `&mut self` in every caller, and closing takes the connection itself.
        let mut conn = self.conn.lock().unwrap_or_else(PoisonError::into_inner);
        conn.as_mut().map(work)
    }

    /// Take the connection over from its worker, which has answered its last command. `false`
    /// when a commit on it may wait for the disk: that stays off the calling thread.
    pub fn hold(&mut self) -> bool {
        let held = self.with(|conn| {
            let journal = conn.first(c"PRAGMA journal_mode", |stmt| {
                // SAFETY: the statement is at a row with this column; the text is copied.
                unsafe { c_str(ffi::sqlite3_column_text(stmt, 0).cast::<c_char>()) }
            })??;
            let number = |stmt| {
                // SAFETY: as above.
                unsafe { ffi::sqlite3_column_int(stmt, 0) }
            };
            // A WAL is synced by a commit from FULL (2) on.
            let quick = match &*journal {
                "wal" => conn.first(c"PRAGMA synchronous", number)? < 2,
                // The file itself is synced, if there is one.
                "memory" | "off" => {
                    conn.is_in_memory() || conn.first(c"PRAGMA synchronous", number)? == 0
                }
                _ => false,
            };
            let busy_ms = conn.first(c"PRAGMA busy_timeout", number)?;
            if quick {
                // SAFETY: the connection is open; `watch` lives as long as `conn`, which
                // `on_close` drops while the connection still exists.
                unsafe {
                    // This thread does not wait for a lock: the worker does.
                    ffi::sqlite3_busy_timeout(conn.db, 0);
                    watch::install(conn.db, conn.watch);
                }
            }
            quick.then_some(busy_ms)
        });
        if let Some(Some(busy_ms)) = held {
            self.busy_ms = busy_ms;
        }
        matches!(held, Some(Some(_)))
    }

    /// Hand the connection back to its worker, as it was before [`Attached::hold`].
    pub fn release(&mut self) {
        let busy_ms = self.busy_ms;
        self.with(|conn| {
            conn.abandon();
            conn.unwatch();
            // SAFETY: the connection is open.
            unsafe { ffi::sqlite3_busy_timeout(conn.db, busy_ms) };
        });
    }

    /// Run a statement on this thread. `None`: it failed, may take long or is not for this
    /// thread. It then changed nothing, and the worker is to run it if the transaction is still
    /// open ([`Attached::ended`]).
    pub fn query(&mut self, sql: &str, params: &[Param<'_>]) -> Option<Rows> {
        self.with(|conn| match conn.try_query(sql, params) {
            Ok(Some(rows)) => {
                conn.judge_again();
                Some(rows)
            }
            // Half a read is no use to the worker, which begins anew. Do not try soon again.
            Ok(None) => {
                conn.abandon();
                conn.slots[conn.last].1.skip.set(SKIPPED);
                None
            }
            Err(Fallback) => None,
        })?
    }

    /// Run `BEGIN`, `COMMIT`, `ROLLBACK`, `SAVEPOINT` or the like. `false`: it met a lock, and the
    /// worker, which can wait, is to run it if the transaction is still open.
    ///
    /// # Errors
    /// What SQLite refused it for. To run it again could store what was reported as failed.
    pub fn control(&mut self, sql: &str) -> Result<bool, Failure> {
        self.with(|conn| {
            conn.abandon();
            conn.watch().begin();
            // A commit that is interrupted would lose the transaction.
            conn.watch().whole();
            if conn.exec(sql).is_ok() {
                return Ok(true);
            }
            let failure = conn.last_failure();
            match failure.code & 0xff {
                // OK: the text never reached SQLite.
                ffi::SQLITE_OK | ffi::SQLITE_BUSY | ffi::SQLITE_LOCKED => Ok(false),
                _ => Err(failure),
            }
        })
        .unwrap_or(Ok(false))
    }

    /// Why no transaction is open: what the last statement failed with. SQLite rolls the whole
    /// transaction back over a full disk, an I/O error or `ON CONFLICT ROLLBACK`; a statement that
    /// ran now would be stored alone. `None` while one is open.
    #[must_use]
    pub fn ended(&self) -> Option<Failure> {
        self.with(|conn| {
            // SAFETY: the connection is open.
            if unsafe { ffi::sqlite3_get_autocommit(conn.db) } == 0 {
                return None;
            }
            let failure = conn.last_failure();
            Some(match failure.code {
                ffi::SQLITE_OK | ffi::SQLITE_ROW | ffi::SQLITE_DONE => Failure {
                    code: ffi::SQLITE_ABORT_ROLLBACK,
                    message: "abort due to ROLLBACK".to_owned(),
                },
                _ => failure,
            })
        })?
    }
}

impl ReadConn {
    /// The statement cache for an open connection of sqlx, which stays open when this is dropped.
    fn attached(db: *mut ffi::sqlite3) -> Self {
        // SAFETY: `db` is open. The name is NUL-terminated, or null without a file, and copied.
        let path = unsafe { c_str(ffi::sqlite3_db_filename(db, c"main".as_ptr())) };
        Self {
            db,
            attached: true,
            writable: false,
            path: path.map_or_else(Default::default, |path| path.into_string().into()),
            watch: Box::into_raw(Box::<Watch>::default()),
            paused: None,
            slots: Vec::new(),
            index: std::collections::HashMap::default(),
            last: usize::MAX,
            seen: 0,
            clears: true,
        }
    }

    /// Take the callbacks off the connection.
    pub(super) fn unwatch(&self) {
        // SAFETY: the connection is open; no callback is no argument either.
        unsafe {
            ffi::sqlite3_progress_handler(self.db, 0, None, std::ptr::null_mut());
            ffi::sqlite3_commit_hook(self.db, None, std::ptr::null_mut());
        }
    }

    fn is_in_memory(&self) -> bool {
        // SAFETY: the connection is open. The name of its file is NUL-terminated, or null, and
        // empty without a file.
        unsafe {
            let name = ffi::sqlite3_db_filename(self.db, c"main".as_ptr());
            name.is_null() || *name == 0
        }
    }

    /// What the last call on the connection failed with.
    fn last_failure(&self) -> Failure {
        // SAFETY: the connection is open; the message is NUL-terminated and copied at once.
        unsafe {
            Failure {
                code: ffi::sqlite3_extended_errcode(self.db),
                message: c_str(ffi::sqlite3_errmsg(self.db))
                    .unwrap_or_default()
                    .into_string(),
            }
        }
    }

    /// Whether a statement may run on the calling thread. A read can be stopped, a write cannot:
    /// SQLite takes the whole transaction back when it is interrupted. So a write is only for this
    /// thread when its work does not grow with the data.
    pub(super) fn fits(&self, sql: &str, read_only: bool) -> bool {
        let starts = |word: &str| {
            let head = sql.trim_start().get(..word.len());
            head.is_some_and(|head| head.eq_ignore_ascii_case(word))
        };
        if read_only {
            // It would read or set what `hold` has changed.
            const NAME: &[u8] = b"pragma";
            let mut words = sql.as_bytes().windows(NAME.len());
            return !words.any(|word| word.eq_ignore_ascii_case(NAME));
        }
        ["insert", "update", "delete", "replace"]
            .into_iter()
            .any(starts)
            && !self.loops(sql)
    }

    /// Whether the program of a write goes back, so that its work can grow with the data.
    fn loops(&self, sql: &str) -> bool {
        let Ok(plan) = std::ffi::CString::new(format!("EXPLAIN {sql}")) else {
            return true;
        };
        // An AUTOINCREMENT looks its table up here: one row for each table.
        let counters = self.first(
            c"SELECT rootpage FROM sqlite_schema WHERE name = 'sqlite_sequence'",
            // SAFETY: the statement is at a row with this column.
            |stmt| unsafe { ffi::sqlite3_column_int(stmt, 0) },
        );
        let (mut found, mut any, mut writes) = (false, false, 0);
        // The table each cursor is open on, and those on the rows of the statement itself.
        let mut open = std::collections::HashMap::new();
        let mut own = Vec::new();
        let mut walked = Vec::new();
        self.each_row(&plan, |stmt| {
            any = true;
            // SAFETY: the statement is at a row of a plan: an address, the name of the
            // instruction and its operands. The name is copied.
            let (name, p1, p2) = unsafe {
                (
                    c_str(ffi::sqlite3_column_text(stmt, 1).cast::<c_char>()),
                    ffi::sqlite3_column_int(stmt, 2),
                    ffi::sqlite3_column_int(stmt, 3),
                )
            };
            match name.as_deref() {
                Some("Next" | "Prev") => walked.push((p1, open.get(&p1).copied())),
                // `OR ROLLBACK` and `OR FAIL` leave something behind when they fail.
                Some("Halt" | "HaltIfNull") => found = p1 != 0 && matches!(p2, 1 | 3),
                Some("Insert" | "IdxInsert" | "Delete") => writes += 1,
                Some("OpenEphemeral") => own.push(p1),
                Some("OpenRead" | "OpenWrite") => {
                    open.insert(p1, p2);
                }
                None
                | Some(
                    "VNext" | "SorterNext" | "Program" | "Clear" | "Count" | "RowSetRead"
                    | "RowSetTest" | "Yield",
                ) => found = true,
                _ => {}
            }
            !found
        });
        found
            || !any
            || writes > WRITES
            || walked.iter().any(|(cursor, table)| {
                !own.contains(cursor) && (table.is_none() || *table != counters)
            })
    }

    /// Forget a write that SQLite has compiled anew: a trigger or an index that came since may
    /// make it one that does not fit.
    fn judge_again(&mut self) {
        let p = &self.slots[self.last].1;
        // SAFETY: the statement is live; a zero reset flag only reads the counter.
        if p.writes
            && unsafe { ffi::sqlite3_stmt_status(p.stmt, ffi::SQLITE_STMTSTATUS_REPREPARE, 0) } > 0
        {
            self.forget(self.last);
        }
    }

    /// The first row of a statement of our own. Not cached: SQLite writes the value of a `PRAGMA`
    /// into its program.
    fn first<T>(
        &self,
        sql: &std::ffi::CStr,
        read: impl Fn(*mut ffi::sqlite3_stmt) -> T,
    ) -> Option<T> {
        let mut out = None;
        self.each_row(sql, |stmt| {
            out = Some(read(stmt));
            false
        });
        out
    }

    /// Give `row` the statement at each row, until it says `false`.
    fn each_row(&self, sql: &std::ffi::CStr, mut row: impl FnMut(*mut ffi::sqlite3_stmt) -> bool) {
        let mut stmt = std::ptr::null_mut();
        // SAFETY: the connection is open and used by this thread only; `sql` is NUL-terminated.
        // The statement, null when it does not compile, is finalized once.
        unsafe {
            ffi::sqlite3_prepare_v2(
                self.db,
                sql.as_ptr(),
                -1,
                &raw mut stmt,
                std::ptr::null_mut(),
            );
            while !stmt.is_null() && ffi::sqlite3_step(stmt) == ffi::SQLITE_ROW && row(stmt) {}
            ffi::sqlite3_finalize(stmt);
        }
    }
}
