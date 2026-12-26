//! loco-orm integration tests (qgen/sr). Each module below was its own test binary; it
//! shares the one `scratch`/`common` declared below, and `tools/test_units.sh` runs each one as its own
//! process so they never share a database or process-global state.

#![recursion_limit = "512"]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::items_after_statements,
    clippy::float_cmp,
    reason = "test code"
)]

#[path = "../w4_support/common.rs"]
mod common;
#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

mod grp_qgen_sr;

/// Postgres tests reach the server only through `common::pg_url` (a schema of the test's own) or
/// `common::pg_server_url` (a test that makes its own database or schema). Reading `ORM_PG_URL`
/// directly connects to `public`, whose leftovers break every later suite sharing the database.
#[test]
fn no_test_reads_orm_pg_url_directly() {
    fn walk(dir: &std::path::Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs")
                && !path.ends_with("w4_support/common.rs")
            {
                let text = std::fs::read_to_string(&path).unwrap();
                let direct = ["var(\"ORM_PG_URL\")", "var_os(\"ORM_PG_URL\")"];
                if direct.iter().any(|d| text.contains(d)) {
                    out.push(path.display().to_string());
                }
            }
        }
    }
    let mut offenders = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"),
        &mut offenders,
    );
    assert!(
        offenders.is_empty(),
        "these tests read ORM_PG_URL directly; use common::pg_url() instead: {offenders:#?}"
    );
}
