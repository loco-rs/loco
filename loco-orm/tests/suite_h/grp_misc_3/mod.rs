//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

use crate::scratch;

use crate::common;

mod d971_pg_kinds;
mod m_migrate;
mod seaorm_import;
