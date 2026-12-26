//! Own-connection access: a `sqlite3*` the caller steps on its own thread, read-only
//! ([`ReadConn::open`]) or for single autocommit INSERT/UPDATE/DELETE ([`ReadConn::open_rw`]).
//!
//! sqlx runs `sqlite3_step` on a worker thread and sends every row back over a channel, then
//! `sqlite3_value_dup`s each column. A [`ReadConn`] is opened beside the sqlx pool, read-only,
//! and runs prepare / bind / step / copy on the calling thread into owned [`Cell`]s, with a
//! per-connection prepared-statement cache. Reads only. Any failure is [`Fallback`]: the caller
//! reruns the statement through sqlx, which keeps its error text and semantics (reads are
//! idempotent). A statement may hold the thread for a few milliseconds (`watch.rs`): a read
//! then stops at its next row and can go on elsewhere ([`ReadConn::try_query`]), and one that has
//! no row to stop at is interrupted, which is a failure like any other. `lock_handle()` is NOT
//! used: it deadlocks under repeated use.
//!
//! [`Attached`] does the same on a connection of sqlx, for a transaction, while its worker rests.

mod attached;

pub use crate::watch::StopOnDrop;
use crate::watch::{self, Watch};
pub use attached::Attached;
use libsqlite3_sys as ffi;
use std::ffi::{c_char, c_int, c_void};
use std::sync::Arc;
use std::time::{Duration, Instant};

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

impl Param<'_> {
    const fn is_number(&self) -> bool {
        matches!(self, Self::Int(_) | Self::Real(_))
    }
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
    /// The rows before these, in parts of their own: a long result can be freed as it is used.
    pub before: Vec<Self>,
}

/// A part of a result ends with this many rows, or once its text and blobs take [`PART_BYTES`].
const PART_ROWS: usize = 128;
const PART_BYTES: usize = 1 << 18;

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
    /// The connection is one of sqlx, which closes it ([`Attached`]).
    attached: bool,
    writable: bool,
    path: std::path::PathBuf,
    /// Shared with the callbacks of `db`; from `Box::into_raw`, freed once `db` is closed.
    watch: *mut Watch,
    /// The read that stopped at a row to give the thread back.
    paused: Option<Box<Paused>>,
    /// Prepared statements with their SQL, and the slot of each SQL text.
    slots: Vec<(Box<str>, Prepared)>,
    index: std::collections::HashMap<Box<str>, usize, std::hash::BuildHasherDefault<Fx>>,
    /// The slot of the statement run last: a repeated statement is found by comparing text, not hashing it.
    last: usize,
    /// [`SEEN_CONNECTION`] / [`SEEN_SESSION`] bits of statements refused for naming connection state.
    seen: u8,
    /// Whether the bindings of the running statement go when it ends. Numbers stay: in an analyzed
    /// database SQLite plans a statement again once they are cleared, but not when the same
    /// number is bound again.
    clears: bool,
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
    /// It changes data: once it has a row it has run, and must not run again elsewhere.
    writes: bool,
    names: Arc<[Box<str>]>,
    decl: Arc<[Box<str>]>,
    /// SQLite's count of automatic re-prepares when the shape was last checked.
    reprepared: std::cell::Cell<c_int>,
    /// Sizes of the last result's first part (cells, text bytes, blob bytes): the next run reserves them
    /// up front instead of growing (and copying) its buffers row by row.
    sizes: std::cell::Cell<[usize; 3]>,
    /// Runs still to be refused: the statement was interrupted a short while ago, and trying it
    /// each time would add the budget to each run.
    skip: std::cell::Cell<u32>,
    /// For a statement that walks a whole table in one instruction, which no budget ends: the
    /// runs since the database was last measured, and whether it is too big for it.
    whole_table: Option<std::cell::Cell<(u32, bool)>>,
}

/// Runs refused after an interrupt.
const SKIPPED: u32 = 32;
/// A table is walked in one instruction only in a database file up to this size.
const WALKED_BYTES: u64 = 16 << 20;
/// Runs of such a statement between two looks at the file.
const MEASURED_EVERY: u32 = 64;

impl Prepared {
    /// Every cell starts on a character boundary (checked per cell), so a valid buffer means
    /// every cell's text is valid on its own.
    fn rows(&self, part: Part, before: Vec<Rows>) -> Result<Rows, Fallback> {
        Ok(Rows {
            names: Arc::clone(&self.names),
            decl: Arc::clone(&self.decl),
            cells: part.cells,
            text: String::from_utf8(part.text).map_err(|_| Fallback)?,
            bytes: part.bytes,
            changed: 0,
            before,
        })
    }

    /// Whether this run is to be refused, because it would likely hold the thread for long.
    #[inline]
    fn declines(&self, path: &std::path::Path) -> bool {
        let skip = self.skip.get();
        if skip > 0 {
            self.skip.set(skip - 1);
            return true;
        }
        self.whole_table.as_ref().is_some_and(|table| {
            let (runs, mut big) = table.get();
            if runs == 0 {
                big = std::fs::metadata(path).map_or(true, |file| file.len() > WALKED_BYTES);
            }
            table.set(((runs + 1) % MEASURED_EVERY, big));
            big
        })
    }
}

/// A read stopped at a row: the slot of its statement, and the rows so far.
struct Paused {
    slot: usize,
    stmt: *mut ffi::sqlite3_stmt,
    gathered: Gathered,
}

/// The rows of a statement that is running. Text is gathered as bytes and checked as UTF-8 once,
/// when the statement is done.
struct Gathered {
    /// The parts that are full, before `part`.
    full: Vec<Part>,
    part: Part,
    /// The columns are not those of the [`Prepared`]: the schema has changed since.
    reshaped: bool,
    /// The most any of `full` holds.
    most: [usize; 3],
}

#[derive(Default)]
struct Part {
    cells: Vec<Cell>,
    text: Vec<u8>,
    bytes: Vec<u8>,
}

impl Part {
    fn with_capacity([cells, text, bytes]: [usize; 3]) -> Self {
        Self {
            cells: Vec::with_capacity(cells),
            text: Vec::with_capacity(text),
            bytes: Vec::with_capacity(bytes),
        }
    }

    const fn sizes(&self) -> [usize; 3] {
        [self.cells.len(), self.text.len(), self.bytes.len()]
    }
}

impl Gathered {
    /// Go on in a new part of the size of the largest so far: a buffer that is a few bytes short
    /// doubles, and texts differ in length.
    #[cold]
    fn turn(&mut self) {
        for (most, size) in self.most.iter_mut().zip(self.part.sizes()) {
            *most = size.max(*most);
        }
        let [cells, text, bytes] = self.most;
        let next = Part::with_capacity([cells, text.min(PART_BYTES), bytes.min(PART_BYTES)]);
        self.full.push(std::mem::replace(&mut self.part, next));
    }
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
            attached: false,
            writable,
            path: path.to_owned(),
            watch: Box::into_raw(Box::default()),
            paused: None,
            slots: Vec::new(),
            index: std::collections::HashMap::default(),
            last: usize::MAX,
            seen: 0,
            clears: true,
        };
        // SAFETY: `db` is the open handle just made.
        unsafe { ffi::sqlite3_busy_timeout(db, c_int::try_from(busy_ms).unwrap_or(c_int::MAX)) };
        for (name, value) in pragmas {
            let sql = format!("PRAGMA {name} = {value}");
            let _ = conn.exec(&sql);
        }
        // SAFETY: `db` is the open handle just made; `watch` is freed after it is closed.
        unsafe { watch::install(db, conn.watch) };
        Ok(conn)
    }

    #[inline]
    const fn watch(&self) -> &Watch {
        // SAFETY: from `Box::into_raw`, freed only in `drop`; only shared references are made.
        unsafe { &*self.watch }
    }

    /// Let the statement under way ([`ReadConn::try_query`] stopped at a row) work without a
    /// budget: for a thread that nothing else waits for. Dropping the guard interrupts it.
    #[must_use]
    pub fn unhurried(&self) -> StopOnDrop {
        self.watch().unhurried()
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

    fn slot(&mut self, sql: &str) -> Result<usize, Fallback> {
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
        Ok(i)
    }

    /// The state bits of statements this connection refused since the last call.
    pub fn take_seen(&mut self) -> u8 {
        std::mem::take(&mut self.seen)
    }

    /// Forget a read that stopped at a row and was not finished.
    fn abandon(&mut self) {
        if let Some(paused) = self.paused.take() {
            self.end(paused.stmt);
        }
    }

    /// End a run of `stmt`, whatever rows are left, and give the rows it changed.
    fn end(&self, stmt: *mut ffi::sqlite3_stmt) -> c_int {
        // SAFETY: `stmt` is a live statement of this connection; reset ends its implicit
        // transaction, and clearing the bindings drops the pointers into the caller's `params`
        // before they can dangle: numbers have none.
        unsafe {
            ffi::sqlite3_reset(stmt);
            if self.clears {
                ffi::sqlite3_clear_bindings(stmt);
            }
            ffi::sqlite3_changes(self.db)
        }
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
            writes: false,
            names: Arc::from([]),
            decl: Arc::from([]),
            reprepared: std::cell::Cell::new(0),
            sizes: std::cell::Cell::new([0; 3]),
            skip: std::cell::Cell::new(0),
            whole_table: None,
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
        let fits = if self.attached {
            self.fits(sql, read_only)
        } else {
            self.writable != read_only
        };
        if !fits || (read_only && ncols == 0) {
            return Err(fail(guard));
        }
        // SAFETY: `raw` is live.
        let Ok((names, decl)) = (unsafe { columns(raw) }) else {
            return Err(fail(guard));
        };
        Ok(Prepared {
            stmt: raw,
            writes: !read_only,
            names,
            decl,
            reprepared: std::cell::Cell::new(0),
            sizes: std::cell::Cell::new([0; 3]),
            skip: std::cell::Cell::new(0),
            whole_table: self
                .walks_a_table(sql)
                .then(|| std::cell::Cell::new((0, false))),
        })
    }

    /// Whether `sql` counts or empties a table in one instruction, which cannot be interrupted.
    /// Only `count(*)` and `DELETE` compile to one, so the plan of anything else is not read.
    fn walks_a_table(&self, sql: &str) -> bool {
        let head = if self.writable { "delete" } else { "count" };
        let b = sql.as_bytes();
        if !b
            .windows(head.len())
            .any(|w| w.eq_ignore_ascii_case(head.as_bytes()))
        {
            return false;
        }
        let Ok(plan) = std::ffi::CString::new(format!("EXPLAIN {sql}")) else {
            return false;
        };
        let mut stmt: *mut ffi::sqlite3_stmt = std::ptr::null_mut();
        let mut found = false;
        // SAFETY: `self.db` is open and used only by this thread; `plan` is NUL-terminated and
        // outlives the statement, which is stepped and finalized here (a null one is allowed).
        // Column 1 of a plan is the name of the instruction, copied at once.
        unsafe {
            ffi::sqlite3_prepare_v2(
                self.db,
                plan.as_ptr(),
                -1,
                &raw mut stmt,
                std::ptr::null_mut(),
            );
            while !found && !stmt.is_null() && ffi::sqlite3_step(stmt) == ffi::SQLITE_ROW {
                found = c_str(ffi::sqlite3_column_text(stmt, 1).cast::<c_char>())
                    .is_some_and(|name| matches!(&*name, "Count" | "Clear"));
            }
            ffi::sqlite3_finalize(stmt);
        }
        found
    }

    /// Start a read whose rows are taken in chunks ([`RowReader::chunk`]). The reader owns the
    /// connection until [`RowReader::into_conn`].
    ///
    /// # Errors
    /// The connection back, when the statement cannot run here (as for [`ReadConn::query`]).
    pub fn read(mut self, sql: &str, params: &[Param<'_>]) -> Result<RowReader, Self> {
        self.abandon();
        self.watch().begin();
        self.clears = !params.iter().all(Param::is_number);
        let Ok(slot) = self.slot(sql) else {
            return Err(self);
        };
        let p = &self.slots[slot].1;
        if p.declines(&self.path) {
            return Err(self);
        }
        let (stmt, names, decl) = (p.stmt, Arc::clone(&p.names), Arc::clone(&p.decl));
        let reader = RowReader {
            slot,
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
        if let Some(rows) = self.try_query(sql, params)? {
            return Ok(rows);
        }
        let _alone = self.unhurried();
        self.finish()
    }

    /// [`ReadConn::query`], or `None` when a read with many rows has held the thread for long
    /// enough: [`ReadConn::finish`] goes on with it, on any thread.
    ///
    /// # Errors
    /// As for [`ReadConn::query`]. A statement that works for milliseconds without a row to stop
    /// at is interrupted, and so are writes: they then changed nothing.
    pub fn try_query(&mut self, sql: &str, params: &[Param<'_>]) -> Result<Option<Rows>, Fallback> {
        self.abandon();
        self.watch().begin();
        self.clears = !params.iter().all(Param::is_number);
        let slot = self.slot(sql)?;
        let p = &self.slots[slot].1;
        if p.declines(&self.path) {
            return Err(Fallback);
        }
        // A read may go on after `params` are gone; a write ends in this call.
        let keep = if self.writable {
            ffi::SQLITE_STATIC()
        } else {
            ffi::SQLITE_TRANSIENT()
        };
        // Capped, so one large result does not make every later run reserve as much.
        let [cells, text, bytes] = p.sizes.get();
        let mut gathered = Gathered {
            full: Vec::new(),
            part: Part::with_capacity([cells, text.min(PART_BYTES), bytes.min(PART_BYTES)]),
            reshaped: false,
            most: [0; 3],
        };
        if self.attached && p.writes {
            self.watch().whole();
        }
        let out = bind(p.stmt, params, keep)
            .and_then(|()| run(p, &mut gathered, true, (!p.writes).then(|| self.watch())));
        if matches!(out, Ok(false)) {
            self.paused = Some(Box::new(Paused {
                slot,
                stmt: p.stmt,
                gathered,
            }));
            return Ok(None);
        }
        self.settle(slot, gathered, out.map(|_| ())).map(Some)
    }

    /// The rest of the read that [`ReadConn::try_query`] stopped at a row, to its end.
    ///
    /// # Errors
    /// As for [`ReadConn::query`]; also when there is no such read, or it was stopped by the guard
    /// of [`ReadConn::unhurried`].
    pub fn finish(&mut self) -> Result<Rows, Fallback> {
        let paused = *self.paused.take().ok_or(Fallback)?;
        let mut gathered = paused.gathered;
        let out = run(&self.slots[paused.slot].1, &mut gathered, false, None);
        self.settle(paused.slot, gathered, out.map(|_| ()))
    }

    /// End the run of the statement in `slot` and hand its rows over.
    fn settle(
        &mut self,
        slot: usize,
        gathered: Gathered,
        out: Result<(), Fallback>,
    ) -> Result<Rows, Fallback> {
        let p = &mut self.slots[slot].1;
        let out = out.and_then(|()| {
            if gathered.reshaped {
                // SAFETY: `stmt` is live.
                (p.names, p.decl) = unsafe { columns(p.stmt)? };
            }
            Ok(())
        });
        let p = &self.slots[slot].1;
        let changed = self.end(p.stmt);
        let rows = out.and_then(|()| {
            let Gathered { full, part, .. } = gathered;
            p.sizes.set(full.first().unwrap_or(&part).sizes());
            let before = full
                .into_iter()
                .map(|part| p.rows(part, Vec::new()))
                .collect::<Result<_, _>>()?;
            p.rows(part, before)
        });
        match rows {
            Ok(rows) => Ok(Rows {
                changed: u64::try_from(changed).unwrap_or(0),
                ..rows
            }),
            Err(e) => {
                if self.watch().is_interrupted() {
                    p.skip.set(SKIPPED);
                } else {
                    self.forget(slot);
                }
                Err(e)
            }
        }
    }

    /// Drop a statement that failed from the cache.
    fn forget(&mut self, slot: usize) {
        let (sql, p) = self.slots.swap_remove(slot);
        self.index.remove(&*sql);
        // SAFETY: cached on this connection, finalized once.
        unsafe { ffi::sqlite3_finalize(p.stmt) };
        // The statement moved into the freed slot keeps its index entry right.
        if let Some((moved, _)) = self.slots.get(slot)
            && let Some(at) = self.index.get_mut(&**moved)
        {
            *at = slot;
        }
    }
}

impl Drop for ReadConn {
    fn drop(&mut self) {
        self.clear_cache();
        // SAFETY: all statements are finalized above, so close cannot fail with BUSY. `watch` came
        // from `Box::into_raw`, and the closed connection calls it no more.
        unsafe {
            if self.attached {
                self.unwatch();
            } else {
                ffi::sqlite3_close(self.db);
            }
            drop(Box::from_raw(self.watch));
        }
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

/// A chunk ends early once its cells, text and blobs take this much.
const CHUNK_BYTES: usize = 1 << 20;
/// Rows of a chunk between two looks at the clock.
const TIMED_ROWS: usize = 32;

impl RowReader {
    /// Whether every row was read (or the read failed).
    #[must_use]
    pub const fn is_done(&self) -> bool {
        self.done
    }

    /// Read on without a budget: for a thread that nothing else waits for. The rows handed out
    /// so far cannot be read again, so a read that goes on must not be interrupted for its time.
    /// Dropping the guard interrupts it.
    #[must_use]
    pub fn unhurried(&self) -> StopOnDrop {
        self.conn.unhurried()
    }

    /// Whether the read was interrupted because it held the thread for too long.
    #[must_use]
    pub const fn is_interrupted(&self) -> bool {
        self.conn.watch().is_interrupted()
    }

    /// Read up to `rows` more rows, fewer once `within` is over, and what stopped the read if it
    /// failed after them. Text that is not UTF-8 comes as a blob, so only reading that cell as
    /// text fails.
    pub fn chunk(&mut self, rows: usize, within: Duration) -> (Rows, Option<Failure>) {
        let began = Instant::now();
        self.conn.watch().rest();
        let ncols = self.names.len();
        let mut out = Rows {
            names: Arc::clone(&self.names),
            decl: Arc::clone(&self.decl),
            cells: Vec::new(),
            text: String::new(),
            bytes: Vec::new(),
            changed: 0,
            before: Vec::new(),
        };
        let mut failure = None;
        let mut taken = 0;
        while taken < rows
            && out.text.len() + out.bytes.len() + size_of::<Cell>() * out.cells.len() < CHUNK_BYTES
            && !self.done
            && failure.is_none()
            && !(taken > 0
                && (taken % TIMED_ROWS == 0 || self.conn.watch().is_tired())
                && began.elapsed() >= within)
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
                            let (at, text) = (out.text.len(), &mut out.text);
                            let keep = |s: &str| text.push_str(s);
                            read_checked_cell(self.stmt, i as c_int, at, keep, &mut out.bytes)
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
        self.conn.end(self.stmt);
        if self.is_interrupted()
            && let Some((_, p)) = self.conn.slots.get(self.slot)
        {
            p.skip.set(SKIPPED);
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

/// Step the bound statement of `p` to its end (`true`), or until `watch` is tired of it at a row
/// (`false`). `first`: it has not been stepped yet.
fn run(
    p: &Prepared,
    into: &mut Gathered,
    mut first: bool,
    watch: Option<&Watch>,
) -> Result<bool, Fallback> {
    let (stmt, mut ncols) = (p.stmt, p.names.len());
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
                if now != p.reprepared.get() {
                    p.reprepared.set(now);
                    if !shape_holds(stmt, &p.names) {
                        if !p.writes {
                            return Err(Fallback);
                        }
                        into.reshaped = true;
                        // SAFETY: `stmt` is live.
                        let now = unsafe { ffi::sqlite3_column_count(stmt) };
                        ncols = usize::try_from(now).unwrap_or(0);
                    }
                }
            }
        }
        match rc {
            ffi::SQLITE_ROW => {
                let part = &into.part;
                if part.cells.len() >= ncols * PART_ROWS
                    || part.text.len() + part.bytes.len() >= PART_BYTES
                {
                    into.turn();
                }
                let Part { cells, text, bytes } = &mut into.part;
                cells.reserve(ncols);
                for i in 0..ncols {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_possible_wrap,
                        reason = "`i < ncols`, which SQLite returned as a `c_int`"
                    )]
                    let ci = i as c_int;
                    // SAFETY: after SQLITE_ROW every column index < ncols is readable (the
                    // contract of `read_cell` and `read_checked_cell`).
                    let cell = unsafe {
                        if p.writes {
                            // The text is kept as it is: a write cannot be run again for it.
                            let at = text.len();
                            let keep = |s: &str| text.extend_from_slice(s.as_bytes());
                            read_checked_cell(stmt, ci, at, keep, bytes)?
                        } else {
                            read_cell(stmt, ci, text, bytes)?
                        }
                    };
                    cells.push(cell);
                }
                if watch.is_some_and(Watch::is_tired) {
                    return Ok(false);
                }
            }
            ffi::SQLITE_DONE => return Ok(true),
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

/// Names of the columns, and their declared types in lower case.
type Columns = (Arc<[Box<str>]>, Arc<[Box<str>]>);

/// # Safety
/// `stmt` is live.
unsafe fn columns(stmt: *mut ffi::sqlite3_stmt) -> Result<Columns, Fallback> {
    // SAFETY: this function's contract.
    let count = unsafe { ffi::sqlite3_column_count(stmt) };
    let len = usize::try_from(count).unwrap_or(0);
    let (mut names, mut decl) = (Vec::with_capacity(len), Vec::with_capacity(len));
    for i in 0..count {
        // SAFETY: `i < count`; the strings are NUL-terminated, valid until the next
        // prepare/step/finalize, and copied immediately.
        let (n, d) = unsafe {
            (
                c_str(ffi::sqlite3_column_name(stmt, i)),
                c_str(ffi::sqlite3_column_decltype(stmt, i)),
            )
        };
        names.push(n.ok_or(Fallback)?);
        decl.push(d.unwrap_or_default().to_ascii_lowercase().into_boxed_str());
    }
    Ok((names.into(), decl.into()))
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

/// SQLite's own text for a REAL (`%!.17g`, what `sqlite3_column_text` gives), for a cell read
/// as text.
#[must_use]
pub fn real_text(v: f64) -> String {
    let mut buf = [0 as c_char; 64];
    // SAFETY: the buffer is 64 bytes and `sqlite3_snprintf` writes at most that many, NUL
    // terminated; the format and the double match.
    unsafe {
        ffi::sqlite3_snprintf(64, buf.as_mut_ptr(), c"%!.17g".as_ptr(), v);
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

/// [`read_cell`] into checked text of `at` bytes so far: a value that is not UTF-8 becomes a blob.
///
/// # Safety
/// As for [`read_cell`].
unsafe fn read_checked_cell(
    stmt: *mut ffi::sqlite3_stmt,
    ci: c_int,
    at: usize,
    keep: impl FnOnce(&str),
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
            let off = u32::try_from(at).map_err(|_| Fallback)?;
            keep(s);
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

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Connection;

    /// In an analyzed database SQLite plans for the bound value. The same number again is the
    /// same plan.
    #[tokio::test]
    async fn a_repeated_number_is_not_planned_again() {
        let path = std::env::temp_dir().join(format!("loco-replan-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let url = format!("sqlite://{}?mode=rwc", path.display());
        let mut db = sqlx::SqliteConnection::connect(&url).await.unwrap();
        sqlx::raw_sql(
            "CREATE TABLE t (id INTEGER PRIMARY KEY, n INTEGER);
             CREATE INDEX t_n ON t (n);
             WITH RECURSIVE s (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM s WHERE i < 1000)
             INSERT INTO t SELECT i, i % 50 FROM s;
             ANALYZE;",
        )
        .execute(&mut db)
        .await
        .unwrap();
        let mut conn = ReadConn::open(&path, 10, &[]).unwrap();
        let mut planned = |n: i64| {
            let rows = conn
                .query("SELECT id FROM t WHERE n = ?", &[Param::Int(n)])
                .unwrap();
            assert_eq!(rows.cells.len(), 20);
            // SAFETY: a live statement of `conn`; the count is only read.
            unsafe {
                ffi::sqlite3_stmt_status(conn.slots[0].1.stmt, ffi::SQLITE_STMTSTATUS_REPREPARE, 0)
            }
        };
        let first = planned(7);
        assert_eq!([planned(7), planned(7), planned(7)], [first; 3]);
        assert!(
            planned(8) > first,
            "SQLite no longer plans by value: drop `clears`"
        );
        drop(conn);
        db.close().await.unwrap();
        let _ = std::fs::remove_file(&path);
    }
}
