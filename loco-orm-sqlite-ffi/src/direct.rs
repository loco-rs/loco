//! Own-connection access: a `sqlite3*` the caller steps on its own thread, read-only
//! ([`ReadConn::open`]) or for single autocommit INSERT/UPDATE/DELETE ([`ReadConn::open_rw`]).
//!
//! sqlx runs `sqlite3_step` on a worker thread and sends every row back over a channel, then
//! `sqlite3_value_dup`s each column. A [`ReadConn`] is opened beside the sqlx pool, read-only,
//! and runs prepare / bind / step / copy on the calling thread into owned [`Cell`]s, with a
//! per-connection prepared-statement cache. Reads only. Any failure is [`Fallback`]: the caller
//! reruns the statement through sqlx, which keeps its error text and semantics (reads are
//! idempotent). `lock_handle()` is NOT used: it deadlocks under repeated use.

use libsqlite3_sys as ffi;
use std::ffi::{c_char, c_int, c_void};
use std::sync::Arc;

/// One bound parameter.
#[derive(Debug, Clone)]
pub enum Param<'a> {
    Null,
    Int(i64),
    Real(f64),
    Text(std::borrow::Cow<'a, str>),
    Blob(&'a [u8]),
    /// Short text held in place, no allocation (a quoted timestamp): the first `len` bytes,
    /// which must be valid UTF-8.
    Inline([u8; 26], u8),
}

/// One result cell, by SQLite storage class; text and blob live in the [`Rows`] heaps.
#[derive(Debug, Clone, Copy)]
pub enum Cell {
    Null,
    Int(i64),
    Real(f64),
    Text(Span),
    Blob(Span),
}

/// A byte range in a [`Rows`] heap.
#[derive(Debug, Clone, Copy)]
pub struct Span {
    off: u32,
    len: u32,
}

/// A [`Cell`] with its text or bytes resolved (borrowed from the [`Rows`]).
#[derive(Debug, Clone, Copy)]
pub enum CellRef<'a> {
    Null,
    Int(i64),
    Real(f64),
    Text(&'a str),
    Blob(&'a [u8]),
}

/// The result of a read: row-major cells plus the column names.
#[derive(Debug)]
pub struct Rows {
    pub names: Arc<[Box<str>]>,
    /// `decltype` of each column, lower-cased, or empty.
    pub decl: Arc<[Box<str>]>,
    pub cells: Vec<Cell>,
    text: String,
    bytes: Vec<u8>,
    /// Rows a write changed (`sqlite3_changes`); meaningless for a read.
    pub changed: u64,
}

impl Rows {
    #[inline]
    #[must_use]
    pub fn width(&self) -> usize {
        self.names.len()
    }

    /// The cell at `at`, with its text or bytes.
    #[allow(
        clippy::inline_always,
        reason = "per-cell read on the result-decode hot path"
    )]
    #[inline(always)]
    #[must_use]
    pub fn get(&self, at: usize) -> CellRef<'_> {
        let range = |s: Span| s.off as usize..(s.off + s.len) as usize;
        match self.cells[at] {
            Cell::Null => CellRef::Null,
            Cell::Int(v) => CellRef::Int(v),
            Cell::Real(v) => CellRef::Real(v),
            Cell::Text(s) => CellRef::Text(&self.text[range(s)]),
            Cell::Blob(s) => CellRef::Blob(&self.bytes[range(s)]),
        }
    }
}

/// The direct path declined or failed; rerun through sqlx for the real error.
#[derive(Debug, Clone, Copy)]
pub struct Fallback;

/// A read-only connection to a database file, with a prepared-statement cache.
pub struct ReadConn {
    db: *mut ffi::sqlite3,
    writable: bool,
    /// Prepared statements with their SQL, and the slot of each SQL text.
    slots: Vec<(Box<str>, Prepared)>,
    index: std::collections::HashMap<Box<str>, usize, std::hash::BuildHasherDefault<Fx>>,
    /// The slot of the statement run last: a repeated statement is found by comparing text, not hashing it.
    last: usize,
    /// [`SEEN_CONNECTION`] / [`SEEN_SESSION`] bits of statements refused for naming connection state.
    seen: u8,
}

/// A read that asks for state of the connection that wrote (`last_insert_rowid()` and friends).
pub const SEEN_CONNECTION: u8 = 1;
/// A write that touches connection-local objects (TEMP, ATTACH, DETACH).
pub const SEEN_SESSION: u8 = 2;

/// Which of the two kinds of connection state `sql` names. One pass: only a position starting
/// with one of these letters can begin a needle. Reads are checked for the first kind, writes
/// for the second.
fn state_named(sql: &str, write: bool) -> u8 {
    let (needles, bit): (&[&[u8]], u8) = if write {
        (&[b"temp", b"attach", b"detach"], SEEN_SESSION)
    } else {
        (
            &[b"last_insert_rowid", b"changes(", b"total_changes"],
            SEEN_CONNECTION,
        )
    };
    let b = sql.as_bytes();
    let hit = (0..b.len()).any(|i| {
        needles.iter().any(|n| {
            b[i].eq_ignore_ascii_case(&n[0])
                && b.get(i..i + n.len())
                    .is_some_and(|w| w.eq_ignore_ascii_case(n))
        })
    });
    if hit {
        bit
    } else {
        0
    }
}

/// `FxHash`: the statement cache is keyed by SQL text the caller controls, so a fast hash will do.
#[derive(Default)]
pub struct Fx(u64);

impl std::hash::Hasher for Fx {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut w = [0u8; 8];
            w[..chunk.len()].copy_from_slice(chunk);
            self.0 =
                (self.0.rotate_left(5) ^ u64::from_le_bytes(w)).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

struct Prepared {
    stmt: *mut ffi::sqlite3_stmt,
    names: Arc<[Box<str>]>,
    decl: Arc<[Box<str>]>,
    /// SQLite's count of automatic re-prepares when the shape was last checked.
    reprepared: std::cell::Cell<c_int>,
    /// Sizes of the last result (cells, text bytes, blob bytes): the next run reserves them
    /// up front instead of growing (and copying) its buffers row by row.
    sizes: std::cell::Cell<[usize; 3]>,
}

// SAFETY: a `sqlite3*` opened with SQLITE_OPEN_NOMUTEX may move between threads as long as only
// one thread uses it at a time. `ReadConn` is `!Sync` (raw pointers) and every method takes
// `&mut self`, so exclusive use is enforced by the borrow checker.
#[allow(
    clippy::non_send_fields_in_send_ty,
    reason = "the raw pointers are what the SAFETY note above covers"
)]
unsafe impl Send for ReadConn {}

const CACHE_CAP: usize = 128;

impl ReadConn {
    /// Open `path` read-only. `busy_ms` is the busy timeout; `pragmas` are `(name, value)` pairs
    /// of plain words applied after the open (a failing one is ignored: it only tunes).
    ///
    /// # Errors
    /// [`Fallback`] when the file cannot be opened read-only.
    pub fn open(
        path: &std::path::Path,
        busy_ms: u32,
        pragmas: &[(&str, &str)],
    ) -> Result<Self, Fallback> {
        Self::open_with(path, busy_ms, pragmas, false)
    }

    /// Open `path` read-write (never creating it) so that [`ReadConn::query`] can run a write.
    ///
    /// # Errors
    /// [`Fallback`] when the file cannot be opened read-write.
    pub fn open_rw(
        path: &std::path::Path,
        busy_ms: u32,
        pragmas: &[(&str, &str)],
    ) -> Result<Self, Fallback> {
        Self::open_with(path, busy_ms, pragmas, true)
    }

    fn open_with(
        path: &std::path::Path,
        busy_ms: u32,
        pragmas: &[(&str, &str)],
        writable: bool,
    ) -> Result<Self, Fallback> {
        let c_path =
            std::ffi::CString::new(path.to_str().ok_or(Fallback)?).map_err(|_| Fallback)?;
        let mut db: *mut ffi::sqlite3 = std::ptr::null_mut();
        // SAFETY: `c_path` is NUL-terminated and outlives the call; `db` receives the handle.
        let rc = unsafe {
            ffi::sqlite3_open_v2(
                c_path.as_ptr(),
                &raw mut db,
                if writable {
                    ffi::SQLITE_OPEN_READWRITE
                } else {
                    ffi::SQLITE_OPEN_READONLY
                } | ffi::SQLITE_OPEN_NOMUTEX,
                std::ptr::null(),
            )
        };
        if rc != ffi::SQLITE_OK {
            if !db.is_null() {
                // SAFETY: a handle from a failed open must still be closed.
                unsafe { ffi::sqlite3_close(db) };
            }
            return Err(Fallback);
        }
        let mut conn = Self {
            db,
            writable,
            slots: Vec::new(),
            index: std::collections::HashMap::default(),
            last: usize::MAX,
            seen: 0,
        };
        // SAFETY: `db` is the open handle just made.
        unsafe { ffi::sqlite3_busy_timeout(db, c_int::try_from(busy_ms).unwrap_or(c_int::MAX)) };
        for (name, value) in pragmas {
            let sql = format!("PRAGMA {name} = {value}");
            let _ = conn.exec(&sql);
        }
        Ok(conn)
    }

    fn exec(&mut self, sql: &str) -> Result<(), Fallback> {
        let c = std::ffi::CString::new(sql).map_err(|_| Fallback)?;
        // SAFETY: `self.db` is open; `c` is NUL-terminated; no callback, no error buffer.
        let rc = unsafe {
            ffi::sqlite3_exec(
                self.db,
                c.as_ptr(),
                None,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if rc == ffi::SQLITE_OK {
            Ok(())
        } else {
            Err(Fallback)
        }
    }

    /// Turn double-quoted string literals off (Rails `strict: true`), like [`crate::set_strict_strings`].
    ///
    /// # Errors
    /// [`Fallback`] when SQLite refuses the setting.
    pub fn set_strict_strings(&mut self, strict: bool) -> Result<(), Fallback> {
        let allow = i32::from(!strict);
        for op in [ffi::SQLITE_DBCONFIG_DQS_DML, ffi::SQLITE_DBCONFIG_DQS_DDL] {
            // SAFETY: as in `set_strict_strings`: open handle, exclusive `&mut self`, int flag
            // and a null out-pointer.
            let rc =
                unsafe { ffi::sqlite3_db_config(self.db, op, allow, std::ptr::null_mut::<i32>()) };
            if rc != ffi::SQLITE_OK {
                return Err(Fallback);
            }
        }
        Ok(())
    }

    fn prepared(&mut self, sql: &str) -> Result<&Prepared, Fallback> {
        let i = match self.slots.get(self.last) {
            Some((last, _)) if **last == *sql => self.last,
            _ => {
                if let Some(&i) = self.index.get(sql) {
                    i
                } else {
                    if self.slots.len() >= CACHE_CAP {
                        self.clear_cache();
                    }
                    // Judged once, when the statement is first seen: a cached statement costs nothing.
                    let seen = state_named(sql, self.writable);
                    if seen != 0 {
                        self.seen |= seen;
                        return Err(Fallback);
                    }
                    let p = self.prepare(sql)?;
                    self.index.insert(sql.into(), self.slots.len());
                    self.slots.push((sql.into(), p));
                    self.slots.len() - 1
                }
            }
        };
        self.last = i;
        Ok(&self.slots[i].1)
    }

    /// The state bits of statements this connection refused since the last call.
    pub fn take_seen(&mut self) -> u8 {
        std::mem::take(&mut self.seen)
    }

    fn clear_cache(&mut self) {
        self.index.clear();
        for (_, p) in self.slots.drain(..) {
            // SAFETY: each cached statement was prepared on this connection and is finalized once.
            unsafe { ffi::sqlite3_finalize(p.stmt) };
        }
    }

    fn prepare(&mut self, sql: &str) -> Result<Prepared, Fallback> {
        let len = c_int::try_from(sql.len()).map_err(|_| Fallback)?;
        let mut raw: *mut ffi::sqlite3_stmt = std::ptr::null_mut();
        let mut tail: *const c_char = std::ptr::null();
        // SAFETY: `self.db` is open and used only by this thread; `sql` is valid for `len` bytes.
        let rc = unsafe {
            ffi::sqlite3_prepare_v2(
                self.db,
                sql.as_ptr().cast::<c_char>(),
                len,
                &raw mut raw,
                &raw mut tail,
            )
        };
        if rc != ffi::SQLITE_OK || raw.is_null() {
            if !raw.is_null() {
                // SAFETY: a non-null statement from prepare is ours to finalize.
                unsafe { ffi::sqlite3_finalize(raw) };
            }
            return Err(Fallback);
        }
        let guard = Prepared {
            stmt: raw,
            names: Arc::from([]),
            decl: Arc::from([]),
            reprepared: std::cell::Cell::new(0),
            sizes: std::cell::Cell::new([0; 3]),
        };
        let fail = |g: Prepared| {
            // SAFETY: `g.stmt` is the live statement made above.
            unsafe { ffi::sqlite3_finalize(g.stmt) };
            Fallback
        };
        // Only one statement per call: a read, or on a writable connection a write.
        let consumed = (tail as usize).wrapping_sub(sql.as_ptr() as usize);
        if consumed < sql.len() && !sql[consumed..].trim().is_empty() {
            return Err(fail(guard));
        }
        // SAFETY: `raw` is live. Transaction control reports read-only, so a write is never one.
        let read_only = unsafe { ffi::sqlite3_stmt_readonly(raw) } != 0;
        // SAFETY: `raw` is live.
        let ncols = usize::try_from(unsafe { ffi::sqlite3_column_count(raw) }).unwrap_or(0);
        if self.writable == read_only || (read_only && ncols == 0) {
            return Err(fail(guard));
        }
        let mut names = Vec::with_capacity(ncols);
        let mut decl = Vec::with_capacity(ncols);
        for i in 0..ncols {
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_possible_wrap,
                reason = "`i < ncols`, which SQLite returned as a `c_int`"
            )]
            let ci = i as c_int;
            // SAFETY: `ci < ncols`; the strings are NUL-terminated, valid until the next
            // prepare/step/finalize, and copied immediately.
            let (n, d) = unsafe {
                (
                    c_str(ffi::sqlite3_column_name(raw, ci)),
                    c_str(ffi::sqlite3_column_decltype(raw, ci)),
                )
            };
            let Some(n) = n else { return Err(fail(guard)) };
            names.push(n);
            decl.push(d.unwrap_or_default().to_ascii_lowercase().into_boxed_str());
        }
        Ok(Prepared {
            stmt: raw,
            names: names.into(),
            decl: decl.into(),
            reprepared: std::cell::Cell::new(0),
            sizes: std::cell::Cell::new([0; 3]),
        })
    }

    /// Start a read whose rows are taken in chunks ([`RowReader::chunk`]). The reader owns the
    /// connection until [`RowReader::into_conn`].
    ///
    /// # Errors
    /// The connection back, when the statement cannot run here (as for [`ReadConn::query`]).
    pub fn read(mut self, sql: &str, params: &[Param<'_>]) -> Result<RowReader, Self> {
        let Ok(p) = self.prepared(sql) else {
            return Err(self);
        };
        let (stmt, names, decl) = (p.stmt, Arc::clone(&p.names), Arc::clone(&p.decl));
        let reader = RowReader {
            slot: self.last,
            conn: self,
            stmt,
            names,
            decl,
            started: false,
            done: false,
        };
        // The bindings are copies: `params` may go before the first row is read.
        if reader.conn.writable || bind(stmt, params, ffi::SQLITE_TRANSIENT()).is_err() {
            return Err(reader.into_conn());
        }
        Ok(reader)
    }

    /// Run a read statement (or, on a writable connection, one INSERT/UPDATE/DELETE, with
    /// RETURNING rows if it has them).
    ///
    /// # Errors
    /// [`Fallback`] on any SQLite error (a busy database included: the statement then changed
    /// nothing), a non-UTF-8 text value, a statement of the wrong kind for this connection, or a
    /// parameter-count mismatch.
    pub fn query(&mut self, sql: &str, params: &[Param<'_>]) -> Result<Rows, Fallback> {
        let p = self.prepared(sql)?;
        let (stmt, names, decl) = (p.stmt, Arc::clone(&p.names), Arc::clone(&p.decl));
        let out = run(stmt, params, &names, &p.reprepared, &p.sizes);
        // SAFETY: `stmt` is live; reset ends the implicit read transaction, and clearing the
        // bindings drops the SQLITE_STATIC pointers into `params` before they can dangle.
        let changed = unsafe {
            ffi::sqlite3_reset(stmt);
            ffi::sqlite3_clear_bindings(stmt);
            ffi::sqlite3_changes(self.db)
        };
        match out {
            Ok((cells, text, bytes)) => Ok(Rows {
                names,
                decl,
                cells,
                text,
                bytes,
                changed: u64::try_from(changed).unwrap_or(0),
            }),
            Err(e) => {
                // A statement that failed is not kept.
                if let Some(i) = self.index.remove(sql) {
                    let (_, p) = self.slots.swap_remove(i);
                    // SAFETY: cached on this connection, finalized once.
                    unsafe { ffi::sqlite3_finalize(p.stmt) };
                    // The statement moved into the freed slot keeps its index entry right.
                    if let Some((moved, _)) = self.slots.get(i)
                        && let Some(at) = self.index.get_mut(&**moved)
                    {
                        *at = i;
                    }
                }
                Err(e)
            }
        }
    }
}

impl Drop for ReadConn {
    fn drop(&mut self) {
        self.clear_cache();
        // SAFETY: all statements are finalized above, so close cannot fail with BUSY.
        unsafe { ffi::sqlite3_close(self.db) };
    }
}

/// Why SQLite stopped a read: its extended result code and message.
#[derive(Debug, Clone)]
pub struct Failure {
    pub code: i32,
    pub message: String,
}

/// An open read: its rows are stepped a chunk at a time on the calling thread.
pub struct RowReader {
    conn: ReadConn,
    slot: usize,
    stmt: *mut ffi::sqlite3_stmt,
    names: Arc<[Box<str>]>,
    decl: Arc<[Box<str>]>,
    started: bool,
    done: bool,
}

// SAFETY: as for `ReadConn`, whose statement `stmt` is: owned with its connection, used by one
// thread at a time through `&mut self`.
#[allow(
    clippy::non_send_fields_in_send_ty,
    reason = "the raw pointers are what the SAFETY note above covers"
)]
unsafe impl Send for RowReader {}

/// A chunk ends early once its text and blobs are this long.
const CHUNK_BYTES: usize = 1 << 18;

impl RowReader {
    /// Whether every row was read (or the read failed).
    #[must_use]
    pub const fn is_done(&self) -> bool {
        self.done
    }

    /// Read up to `rows` more rows, and what stopped the read if it failed after them. Text that
    /// is not UTF-8 comes as a blob, so only reading that cell as text fails.
    pub fn chunk(&mut self, rows: usize) -> (Rows, Option<Failure>) {
        let ncols = self.names.len();
        let mut out = Rows {
            names: Arc::clone(&self.names),
            decl: Arc::clone(&self.decl),
            cells: Vec::new(),
            text: String::new(),
            bytes: Vec::new(),
            changed: 0,
        };
        let mut failure = None;
        let mut taken = 0;
        while taken < rows
            && out.text.len() + out.bytes.len() < CHUNK_BYTES
            && !self.done
            && failure.is_none()
        {
            // SAFETY: `stmt` is a live statement of `self.conn`, not reset since it was bound.
            let rc = unsafe { ffi::sqlite3_step(self.stmt) };
            if !std::mem::replace(&mut self.started, true) && !self.shape_kept(rc) {
                failure = Some(Failure {
                    code: ffi::SQLITE_SCHEMA,
                    message: "database schema has changed".to_owned(),
                });
                break;
            }
            match rc {
                ffi::SQLITE_ROW => {
                    let whole = out.cells.len();
                    out.cells.reserve(ncols);
                    for i in 0..ncols {
                        #[allow(
                            clippy::cast_possible_truncation,
                            clippy::cast_possible_wrap,
                            reason = "`i < ncols`, which SQLite returned as a `c_int`"
                        )]
                        // SAFETY: after SQLITE_ROW every column index < ncols is readable.
                        let cell = unsafe {
                            read_checked_cell(self.stmt, i as c_int, &mut out.text, &mut out.bytes)
                        };
                        let Ok(cell) = cell else {
                            out.cells.truncate(whole);
                            failure = Some(Failure {
                                code: ffi::SQLITE_NOMEM,
                                message: "out of memory".to_owned(),
                            });
                            break;
                        };
                        out.cells.push(cell);
                    }
                    taken += 1;
                }
                ffi::SQLITE_DONE => self.done = true,
                _ => failure = Some(self.failure()),
            }
        }
        self.done |= failure.is_some();
        (out, failure)
    }

    /// As in [`run`]: an automatic re-prepare on the first step may have changed the columns.
    fn shape_kept(&self, rc: c_int) -> bool {
        if rc != ffi::SQLITE_ROW && rc != ffi::SQLITE_DONE {
            return true;
        }
        // SAFETY: `stmt` is live; a zero reset flag only reads the counter.
        let now =
            unsafe { ffi::sqlite3_stmt_status(self.stmt, ffi::SQLITE_STMTSTATUS_REPREPARE, 0) };
        let Some((_, p)) = self.conn.slots.get(self.slot) else {
            return false;
        };
        if now == p.reprepared.get() {
            return true;
        }
        // The count is left as it was when the shape is gone: the next run finds out too.
        let kept = shape_holds(self.stmt, &self.names);
        if kept {
            p.reprepared.set(now);
        }
        kept
    }

    fn failure(&self) -> Failure {
        // SAFETY: the connection is open and its last call was the step that failed; the message
        // is NUL-terminated and copied at once.
        unsafe {
            Failure {
                code: ffi::sqlite3_extended_errcode(self.conn.db),
                message: c_str(ffi::sqlite3_errmsg(self.conn.db))
                    .unwrap_or_default()
                    .into_string(),
            }
        }
    }

    /// End the read and hand its connection back.
    #[must_use]
    pub fn into_conn(self) -> ReadConn {
        // SAFETY: `stmt` is live; reset ends the read transaction, whatever rows are left.
        unsafe {
            ffi::sqlite3_reset(self.stmt);
            ffi::sqlite3_clear_bindings(self.stmt);
        }
        self.conn
    }
}

/// Bind `params` to `stmt`, text and blobs as `keep` says: `SQLITE_STATIC` (the caller keeps
/// `params` until it clears the bindings) or `SQLITE_TRANSIENT` (SQLite copies them).
fn bind(
    stmt: *mut ffi::sqlite3_stmt,
    params: &[Param<'_>],
    keep: ffi::sqlite3_destructor_type,
) -> Result<(), Fallback> {
    // SAFETY: `stmt` is a live prepared statement owned by the calling `ReadConn`.
    let expected = unsafe { ffi::sqlite3_bind_parameter_count(stmt) };
    if usize::try_from(expected).ok() != Some(params.len()) {
        return Err(Fallback);
    }
    for (i, p) in params.iter().enumerate() {
        let idx = c_int::try_from(i + 1).map_err(|_| Fallback)?;
        // SAFETY: `stmt` is live; `idx` is within the parameter count checked above; text and
        // blob outlive the binding or are copied, as `keep` says.
        let rc = unsafe {
            match p {
                Param::Null => ffi::sqlite3_bind_null(stmt, idx),
                Param::Int(v) => ffi::sqlite3_bind_int64(stmt, idx, *v),
                Param::Real(v) => ffi::sqlite3_bind_double(stmt, idx, *v),
                Param::Text(s) => bind_text(stmt, idx, s.as_bytes(), keep),
                Param::Inline(b, n) => {
                    bind_text(stmt, idx, &b[..usize::from(*n).min(b.len())], keep)
                }
                Param::Blob(b) => {
                    if b.is_empty() {
                        ffi::sqlite3_bind_zeroblob(stmt, idx, 0)
                    } else {
                        ffi::sqlite3_bind_blob64(
                            stmt,
                            idx,
                            b.as_ptr().cast::<c_void>(),
                            b.len() as u64,
                            keep,
                        )
                    }
                }
            }
        };
        if rc != ffi::SQLITE_OK {
            return Err(Fallback);
        }
    }
    Ok(())
}

fn run(
    stmt: *mut ffi::sqlite3_stmt,
    params: &[Param<'_>],
    names: &[Box<str>],
    reprepared: &std::cell::Cell<c_int>,
    sizes: &std::cell::Cell<[usize; 3]>,
) -> Result<(Vec<Cell>, String, Vec<u8>), Fallback> {
    let ncols = names.len();
    // `params` outlives every step, and `query` clears the bindings before it returns.
    bind(stmt, params, ffi::SQLITE_STATIC())?;
    // Capped, so one large result does not make every later run reserve as much.
    let [n_cells, n_text, n_bytes] = sizes.get().map(|n| n.min(1 << 16));
    let mut cells: Vec<Cell> = Vec::with_capacity(n_cells);
    // Text is gathered as bytes and checked as UTF-8 once, when the statement is done.
    let (mut text, mut bytes) = (Vec::with_capacity(n_text), Vec::with_capacity(n_bytes));
    let mut first = true;
    loop {
        // SAFETY: `stmt` is live.
        let rc = unsafe { ffi::sqlite3_step(stmt) };
        if first {
            first = false;
            // `sqlite3_prepare_v2` statements re-prepare themselves after a schema change on the
            // first step, which can change a `SELECT *`: the cached shape must still hold. SQLite
            // counts each automatic re-prepare, so the names are compared only when it moved.
            if rc == ffi::SQLITE_ROW || rc == ffi::SQLITE_DONE {
                // SAFETY: `stmt` is live; a zero reset flag only reads the counter.
                let now =
                    unsafe { ffi::sqlite3_stmt_status(stmt, ffi::SQLITE_STMTSTATUS_REPREPARE, 0) };
                if now != reprepared.get() {
                    reprepared.set(now);
                    if !shape_holds(stmt, names) {
                        return Err(Fallback);
                    }
                }
            }
        }
        match rc {
            ffi::SQLITE_ROW => {
                cells.reserve(ncols);
                for i in 0..ncols {
                    // SAFETY: after SQLITE_ROW every column index < ncols is readable (the
                    // contract of `read_cell`).
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_possible_wrap,
                        reason = "`i < ncols`, which SQLite returned as a `c_int`"
                    )]
                    let cell = unsafe { read_cell(stmt, i as c_int, &mut text, &mut bytes)? };
                    cells.push(cell);
                }
            }
            ffi::SQLITE_DONE => {
                sizes.set([cells.len(), text.len(), bytes.len()]);
                // Every cell starts on a character boundary (checked per cell), so a valid
                // buffer means every cell's text is valid on its own.
                let text = String::from_utf8(text).map_err(|_| Fallback)?;
                return Ok((cells, text, bytes));
            }
            _ => return Err(Fallback),
        }
    }
}

/// Bind `s` (UTF-8).
///
/// # Safety
/// `stmt` is live, `idx` is in range, and `s` outlives the binding (until `sqlite3_clear_bindings`)
/// unless `keep` is `SQLITE_TRANSIENT`.
#[allow(
    clippy::cast_possible_truncation,
    reason = "`SQLITE_UTF8` is the constant 1"
)]
unsafe fn bind_text(
    stmt: *mut ffi::sqlite3_stmt,
    idx: c_int,
    s: &[u8],
    keep: ffi::sqlite3_destructor_type,
) -> c_int {
    // SAFETY: per this function's contract.
    unsafe {
        ffi::sqlite3_bind_text64(
            stmt,
            idx,
            s.as_ptr().cast::<c_char>(),
            s.len() as u64,
            keep,
            ffi::SQLITE_UTF8 as u8,
        )
    }
}

fn shape_holds(stmt: *mut ffi::sqlite3_stmt, names: &[Box<str>]) -> bool {
    // SAFETY: `stmt` is live.
    if usize::try_from(unsafe { ffi::sqlite3_column_count(stmt) }).ok() != Some(names.len()) {
        return false;
    }
    names.iter().enumerate().all(|(i, n)| {
        // SAFETY: `i < names.len()` equals the column count; the name is NUL-terminated and
        // compared at once.
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_possible_wrap,
            reason = "`i < names.len()`, the column count SQLite returned as a `c_int`"
        )]
        let p = unsafe { ffi::sqlite3_column_name(stmt, i as c_int) };
        !p.is_null() && unsafe { std::ffi::CStr::from_ptr(p) }.to_bytes() == n.as_bytes()
    })
}

/// SQLite's own text for a REAL (`%!.15g`, what `sqlite3_column_text` gives), for a cell read
/// as text.
#[must_use]
pub fn real_text(v: f64) -> String {
    let mut buf = [0 as c_char; 64];
    // SAFETY: the buffer is 64 bytes and `sqlite3_snprintf` writes at most that many, NUL
    // terminated; the format and the double match.
    unsafe {
        ffi::sqlite3_snprintf(64, buf.as_mut_ptr(), c"%!.15g".as_ptr(), v);
        std::ffi::CStr::from_ptr(buf.as_ptr())
            .to_string_lossy()
            .into_owned()
    }
}

/// # Safety
/// `stmt` is live and positioned on a row; `ci` is a valid column index.
unsafe fn read_cell(
    stmt: *mut ffi::sqlite3_stmt,
    ci: c_int,
    text: &mut Vec<u8>,
    bytes: &mut Vec<u8>,
) -> Result<Cell, Fallback> {
    // SAFETY: caller contract. One `sqlite3_column_value` per cell, then the `sqlite3_value_*`
    // readers on it: each column accessor would repeat the column lookup and the mutex calls.
    // The value is "unprotected", which the SQLite docs only rule out for use from more than one
    // thread; this connection is opened NOMUTEX and used through `&mut ReadConn`. The value lives
    // until the next step, and its text and blob are copied out here. The type is read first,
    // and the text before `sqlite3_value_bytes`, as the SQLite docs require.
    unsafe {
        let v = ffi::sqlite3_column_value(stmt, ci);
        if v.is_null() {
            return Err(Fallback);
        }
        Ok(match ffi::sqlite3_value_type(v) {
            ffi::SQLITE_INTEGER => Cell::Int(ffi::sqlite3_value_int64(v)),
            ffi::SQLITE_FLOAT => Cell::Real(ffi::sqlite3_value_double(v)),
            ffi::SQLITE_TEXT => {
                let p = ffi::sqlite3_value_text(v);
                let n = usize::try_from(ffi::sqlite3_value_bytes(v)).map_err(|_| Fallback)?;
                if p.is_null() {
                    return Err(Fallback);
                }
                let b = std::slice::from_raw_parts(p, n);
                // A cell that starts with a continuation byte would make the buffer valid
                // while splitting a character across two cells.
                if b.first().is_some_and(|&c| c & 0xC0 == 0x80) {
                    return Err(Fallback);
                }
                let off = u32::try_from(text.len()).map_err(|_| Fallback)?;
                text.extend_from_slice(b);
                Cell::Text(Span {
                    off,
                    len: u32::try_from(n).map_err(|_| Fallback)?,
                })
            }
            ffi::SQLITE_BLOB => {
                let p = ffi::sqlite3_value_blob(v);
                let n = usize::try_from(ffi::sqlite3_value_bytes(v)).map_err(|_| Fallback)?;
                let off = u32::try_from(bytes.len()).map_err(|_| Fallback)?;
                if !p.is_null() && n != 0 {
                    bytes.extend_from_slice(std::slice::from_raw_parts(p.cast::<u8>(), n));
                }
                Cell::Blob(Span {
                    off,
                    len: u32::try_from(n).map_err(|_| Fallback)?,
                })
            }
            _ => Cell::Null,
        })
    }
}

/// [`read_cell`] into checked text: a text value that is not UTF-8 becomes a blob.
///
/// # Safety
/// As for [`read_cell`].
unsafe fn read_checked_cell(
    stmt: *mut ffi::sqlite3_stmt,
    ci: c_int,
    text: &mut String,
    bytes: &mut Vec<u8>,
) -> Result<Cell, Fallback> {
    // SAFETY: caller contract; the text is copied out before the next call on `stmt`.
    unsafe {
        let v = ffi::sqlite3_column_value(stmt, ci);
        if v.is_null() {
            return Err(Fallback);
        }
        if ffi::sqlite3_value_type(v) != ffi::SQLITE_TEXT {
            return read_cell(stmt, ci, &mut Vec::new(), bytes);
        }
        let p = ffi::sqlite3_value_text(v);
        let n = usize::try_from(ffi::sqlite3_value_bytes(v)).map_err(|_| Fallback)?;
        if p.is_null() {
            return Err(Fallback);
        }
        let len = u32::try_from(n).map_err(|_| Fallback)?;
        let raw = std::slice::from_raw_parts(p, n);
        Ok(if let Ok(s) = std::str::from_utf8(raw) {
            let off = u32::try_from(text.len()).map_err(|_| Fallback)?;
            text.push_str(s);
            Cell::Text(Span { off, len })
        } else {
            let off = u32::try_from(bytes.len()).map_err(|_| Fallback)?;
            bytes.extend_from_slice(raw);
            Cell::Blob(Span { off, len })
        })
    }
}

/// # Safety
/// `p` is null or a NUL-terminated string valid for the duration of the call.
unsafe fn c_str(p: *const c_char) -> Option<Box<str>> {
    if p.is_null() {
        return None;
    }
    // SAFETY: caller contract.
    let s = unsafe { std::ffi::CStr::from_ptr(p) };
    s.to_str().ok().map(Into::into)
}
