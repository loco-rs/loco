//! Snapshot helper for the seeded shape tests (D142 S7). The differential tests that compared
//! the writer with sea-query became snapshots over the same generated shapes and seeds: each
//! statement is one transcript line, the first [`HEAD`] lines are pinned as text in
//! `testdata/<name>.head`, and the whole transcript by a 64-bit digest in the test.
//!
//! `ORM_SNAP_BLESS=1` rewrites the head file and prints the digest to paste into the test;
//! `ORM_SNAP_DUMP=<dir>` writes the full transcript to `<dir>/<name>.txt` for diffing.

use std::fmt::Write as _;

use crate::ast::Statement;
use crate::error::{Dialect, Result};

const HEAD: usize = 200;

pub struct Snap {
    name: &'static str,
    hash: u64,
    head: String,
    lines: usize,
    dump: Option<String>,
}

impl Snap {
    pub(crate) fn new(name: &'static str) -> Self {
        Self {
            name,
            hash: 0xcbf2_9ce4_8422_2325,
            head: String::new(),
            lines: 0,
            dump: std::env::var_os("ORM_SNAP_DUMP").map(|_| String::new()),
        }
    }

    pub(crate) fn line(&mut self, line: &str) {
        for byte in line.bytes().chain(std::iter::once(b'\n')) {
            self.hash ^= u64::from(byte);
            self.hash = self.hash.wrapping_mul(0x0100_0000_01b3);
        }
        if self.lines < HEAD {
            self.head.push_str(line);
            self.head.push('\n');
        }
        if let Some(dump) = &mut self.dump {
            dump.push_str(line);
            dump.push('\n');
        }
        self.lines += 1;
    }

    /// One transcript line for a rendered statement or its error.
    pub(crate) fn statement(&mut self, case: usize, dialect: Dialect, result: &Result<Statement>) {
        let mut line = String::new();
        let _ = match result {
            Ok(s) => write!(
                line,
                "{case} {dialect:?} OK {} | {:?} | {:?} {}",
                s.sql, s.binds, s.reports, s.skip_cache
            ),
            Err(e) => write!(line, "{case} {dialect:?} ERR {} {e:?}", e.label()),
        };
        self.line(&line);
    }

    #[allow(
        clippy::expect_used,
        reason = "test snapshot I/O: a failed write is the failing test"
    )]
    pub(crate) fn finish(self, digest: u64) {
        let path = format!(
            "{}/src/render/testdata/{}.head",
            env!("CARGO_MANIFEST_DIR"),
            self.name
        );
        if let (Some(dump), Some(dir)) = (&self.dump, std::env::var_os("ORM_SNAP_DUMP")) {
            let _ = std::fs::write(
                std::path::Path::new(&dir).join(format!("{}.txt", self.name)),
                dump,
            );
        }
        if std::env::var_os("ORM_SNAP_BLESS").is_some() {
            std::fs::write(&path, &self.head).expect("write head");
            eprintln!(
                "SNAP {} digest 0x{:016x} lines {}",
                self.name, self.hash, self.lines
            );
            return;
        }
        let want = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            self.head, want,
            "{}: first {HEAD} lines differ from {path}",
            self.name
        );
        assert_eq!(
            self.hash, digest,
            "{}: transcript digest is 0x{:016x} over {} lines (rerun with ORM_SNAP_DUMP=<dir> to diff, \
             ORM_SNAP_BLESS=1 to accept)",
            self.name, self.hash, self.lines
        );
    }
}
