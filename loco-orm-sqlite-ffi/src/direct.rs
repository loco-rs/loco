//! P1 spike: read rows straight off the connection on the caller's thread.
//!
//! sqlx's SQLite driver runs `sqlite3_step` on a worker thread and sends every row back over a
//! channel, then `sqlite3_value_dup`s each column. This module borrows the connection through
//! `lock_handle()` and does prepare / bind / step / copy on the calling thread, into owned
//! [`Cell`]s. Reads only: it blocks the calling (runtime) thread for the duration of the step
//! loop. Any failure is reported as [`Fallback`] and the caller reruns the statement through sqlx,
//! which keeps the error text and semantics of the existing path (reads are idempotent).

use libsqlite3_sys as ffi;
use sqlx::sqlite::LockedSqliteHandle;
use std::ffi::{c_char, c_int, c_void};
use std::sync::Arc;

/// One bound parameter.
#[derive(Debug, Clone, Copy)]
pub enum Param<'a> {
    Null,
    Int(i64),
    Real(f64),
    Text(&'a str),
    Blob(&'a [u8]),
}

/// One owned result cell, by SQLite storage class.
#[derive(Debug, Clone)]
pub enum Cell {
    Null,
    Int(i64),
    Real(f64),
    Text(Box<str>),
    Blob(Box<[u8]>),
}

/// The result of a read: row-major cells plus the column names.
#[derive(Debug)]
pub struct Rows {
    pub names: Arc<[Box<str>]>,
    /// `decltype` of each column, lower-cased, or empty.
    pub decl: Arc<[Box<str>]>,
    pub cells: Vec<Cell>,
}

impl Rows {
    #[must_use]
    pub fn width(&self) -> usize {
        self.names.len()
    }
}

/// The direct path declined or failed; rerun through sqlx for the real error.
#[derive(Debug, Clone, Copy)]
pub struct Fallback;

struct Stmt(*mut ffi::sqlite3_stmt);
impl Drop for Stmt {
    fn drop(&mut self) {
        // SAFETY: `self.0` came from a successful `sqlite3_prepare_v2` and is finalized once.
        unsafe { ffi::sqlite3_finalize(self.0) };
    }
}

/// Run a read statement on the locked connection.
///
/// # Errors
/// [`Fallback`] on any SQLite error, a non-UTF-8 text value, or a statement with no tail we
/// understand (more than one statement).
pub fn query(
    handle: &mut LockedSqliteHandle<'_>,
    sql: &str,
    params: &[Param<'_>],
) -> Result<Rows, Fallback> {
    let db = handle.as_raw_handle().as_ptr();
    let len = c_int::try_from(sql.len()).map_err(|_| Fallback)?;
    let mut raw: *mut ffi::sqlite3_stmt = std::ptr::null_mut();
    let mut tail: *const c_char = std::ptr::null();
    // SAFETY: `db` is the open connection locked by `handle` (exclusive borrow, no other
    // thread uses it). `sql` is valid for `len` bytes; sqlite copies what it needs.
    let rc = unsafe {
        ffi::sqlite3_prepare_v2(db, sql.as_ptr().cast::<c_char>(), len, &mut raw, &mut tail)
    };
    if rc != ffi::SQLITE_OK || raw.is_null() {
        if !raw.is_null() {
            // SAFETY: a non-null statement from prepare is ours to finalize.
            unsafe { ffi::sqlite3_finalize(raw) };
        }
        return Err(Fallback);
    }
    let stmt = Stmt(raw);
    // Only one statement per call.
    let consumed = (tail as usize).wrapping_sub(sql.as_ptr() as usize);
    if consumed < sql.len() && !sql[consumed..].trim().is_empty() {
        return Err(Fallback);
    }
    // SAFETY: `stmt.0` is a live prepared statement.
    let expected = unsafe { ffi::sqlite3_bind_parameter_count(stmt.0) };
    if usize::try_from(expected).ok() != Some(params.len()) {
        return Err(Fallback);
    }
    for (i, p) in params.iter().enumerate() {
        let idx = c_int::try_from(i + 1).map_err(|_| Fallback)?;
        // SAFETY: `stmt.0` is live; `idx` is within the parameter count checked above; text and
        // blob are bound SQLITE_TRANSIENT so sqlite copies them before the call returns.
        let rc = unsafe {
            match *p {
                Param::Null => ffi::sqlite3_bind_null(stmt.0, idx),
                Param::Int(v) => ffi::sqlite3_bind_int64(stmt.0, idx, v),
                Param::Real(v) => ffi::sqlite3_bind_double(stmt.0, idx, v),
                Param::Text(s) => ffi::sqlite3_bind_text64(
                    stmt.0,
                    idx,
                    s.as_ptr().cast::<c_char>(),
                    s.len() as u64,
                    ffi::SQLITE_TRANSIENT(),
                    ffi::SQLITE_UTF8 as u8,
                ),
                Param::Blob(b) => {
                    if b.is_empty() {
                        ffi::sqlite3_bind_zeroblob(stmt.0, idx, 0)
                    } else {
                        ffi::sqlite3_bind_blob64(
                            stmt.0,
                            idx,
                            b.as_ptr().cast::<c_void>(),
                            b.len() as u64,
                            ffi::SQLITE_TRANSIENT(),
                        )
                    }
                }
            }
        };
        if rc != ffi::SQLITE_OK {
            return Err(Fallback);
        }
    }
    // SAFETY: `stmt.0` is live.
    let ncols = usize::try_from(unsafe { ffi::sqlite3_column_count(stmt.0) }).map_err(|_| Fallback)?;
    if ncols == 0 {
        return Err(Fallback);
    }
    let mut names = Vec::with_capacity(ncols);
    let mut decl = Vec::with_capacity(ncols);
    for i in 0..ncols {
        let ci = c_int::try_from(i).map_err(|_| Fallback)?;
        // SAFETY: `ci < ncols`; the returned strings are NUL-terminated and live until the next
        // prepare/step/finalize, so they are copied immediately.
        unsafe {
            names.push(c_str(ffi::sqlite3_column_name(stmt.0, ci)).ok_or(Fallback)?);
            decl.push(
                c_str(ffi::sqlite3_column_decltype(stmt.0, ci))
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .into_boxed_str(),
            );
        }
    }
    let mut cells: Vec<Cell> = Vec::new();
    loop {
        // SAFETY: `stmt.0` is live.
        match unsafe { ffi::sqlite3_step(stmt.0) } {
            ffi::SQLITE_ROW => {
                cells.reserve(ncols);
                for i in 0..ncols {
                    let ci = c_int::try_from(i).map_err(|_| Fallback)?;
                    // SAFETY: after SQLITE_ROW every column index < ncols is readable; the text
                    // and blob pointers are valid until the next step, and are copied here. The
                    // type is read before any conversion, as the SQLite docs require, and text
                    // bytes are read before `sqlite3_column_bytes` per the same rule.
                    let cell = unsafe {
                        match ffi::sqlite3_column_type(stmt.0, ci) {
                            ffi::SQLITE_INTEGER => Cell::Int(ffi::sqlite3_column_int64(stmt.0, ci)),
                            ffi::SQLITE_FLOAT => Cell::Real(ffi::sqlite3_column_double(stmt.0, ci)),
                            ffi::SQLITE_TEXT => {
                                let p = ffi::sqlite3_column_text(stmt.0, ci);
                                let n = usize::try_from(ffi::sqlite3_column_bytes(stmt.0, ci))
                                    .map_err(|_| Fallback)?;
                                if p.is_null() {
                                    return Err(Fallback);
                                }
                                let b = std::slice::from_raw_parts(p, n);
                                Cell::Text(
                                    std::str::from_utf8(b).map_err(|_| Fallback)?.into(),
                                )
                            }
                            ffi::SQLITE_BLOB => {
                                let p = ffi::sqlite3_column_blob(stmt.0, ci);
                                let n = usize::try_from(ffi::sqlite3_column_bytes(stmt.0, ci))
                                    .map_err(|_| Fallback)?;
                                if p.is_null() || n == 0 {
                                    Cell::Blob(Box::default())
                                } else {
                                    Cell::Blob(std::slice::from_raw_parts(p.cast::<u8>(), n).into())
                                }
                            }
                            _ => Cell::Null,
                        }
                    };
                    cells.push(cell);
                }
            }
            ffi::SQLITE_DONE => break,
            _ => return Err(Fallback),
        }
    }
    Ok(Rows { names: names.into(), decl: decl.into(), cells })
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
