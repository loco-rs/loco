//! One test binary for several integration-test files (loco-orm PERF batch 2): each file is a module.

use crate::common;

mod float_arrays;
mod foreign_key_names;
mod quoted_names;
mod rails_helpers;
mod rebuild_children;
mod rebuild_keeps;
mod runner_state;
mod w4_rebuild;
