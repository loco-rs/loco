//! Proof PG (PLAN §3): diagnostic wording. SPEC §15 fixes the first line of the
//! compile error for probes p1, p3, p4, p5, p6 and p7 (p2 is rustc's own message).
//!
//! No expected wording is typed here. The required lines are read from the table in
//! `SPEC.md` §15, and compared with the diagnostics that the trybuild run recorded
//! for the canonical case of each probe (`tests/ui/<case>.stderr`).
//!
//! Those `.stderr` files are written by the verify pass (`TRYBUILD=overwrite`), never
//! by hand. Until they exist a probe is reported as "not recorded" and skipped; set
//! `ORM_PG_REQUIRE=1` to turn a missing recording into a failure.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// The case whose code is the one SPEC §15 shows for the probe.
const CANONICAL: [(&str, &str); 6] = [
    ("p1", "p1_gt_str_on_int"),
    ("p3", "p3_filter_unjoined"),
    ("p4", "p4_missing_title"),
    ("p5", "p5_other_relation_loaded"),
    ("p6", "p6_create_none"),
    ("p7", "p7_gt_integer"),
];

/// SPEC §15: a diagnostic is at most this many lines.
const MAX_LINES: usize = 30;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Read the "Required first line" column of the §15 table, keyed by probe.
fn required_lines() -> BTreeMap<String, String> {
    let path = crate_dir().join("SPEC.md");
    let spec = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("cannot read {}: {error}", path.display()),
    };
    let mut in_section = false;
    let mut out = BTreeMap::new();
    for line in spec.lines() {
        if line.starts_with("## ") {
            in_section = line.starts_with("## 15.");
            continue;
        }
        if !in_section || !line.starts_with("| p") {
            continue;
        }
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').collect();
        assert!(
            cells.len() == 4,
            "SPEC §15: expected four cells in `{line}`"
        );
        let probe = cells[0].trim().to_string();
        // The wording is a Markdown code span delimited by double backticks.
        let cell = cells[3].trim();
        if let Some(inner) = cell
            .strip_prefix("``")
            .and_then(|rest| rest.strip_suffix("``"))
        {
            out.insert(probe, inner.trim().to_string());
        }
    }
    out
}

/// The message of the first diagnostic in a recorded `.stderr`, and its line count.
fn first_diagnostic(stderr: &str) -> (String, usize) {
    let mut lines = stderr.lines();
    let head = lines.next().unwrap_or_default();
    // `error[E0277]: message` or `error: message`.
    let message = match head.split_once(": ") {
        Some((level, rest)) if level.starts_with("error") => rest.to_string(),
        _ => head.to_string(),
    };
    // Newer rustc spells `String` as `std::string::String` inside `on_unimplemented`
    // messages; the spec's wording is toolchain-neutral.
    let message = message.replace("std::string::String", "String");
    let mut count = 1;
    for line in lines {
        if line.starts_with("error") {
            break;
        }
        if !line.trim().is_empty() {
            count += 1;
        }
    }
    // rustc prints `String` as `std::string::String` or `String` by version (path trimming);
    // SPEC §15 names the type, not the toolchain's spelling of its path.
    (message.replace("std::string::String", "String"), count)
}

#[test]
fn spec_table_lists_every_probe() {
    let required = required_lines();
    for (probe, case) in CANONICAL {
        assert!(
            required.contains_key(probe),
            "SPEC §15 has no required first line for {probe}"
        );
        let source = crate_dir().join("tests/ui").join(format!("{case}.rs"));
        assert!(
            source.is_file(),
            "missing canonical case {}",
            source.display()
        );
    }
}

/// Rustc prints some std types with their full path and others without, and the choice has
/// moved between versions (`String` or `std::string::String`). The spec names the short form,
/// so the recorded line is compared with the std paths removed (D1160).
fn stable_paths(line: &str) -> String {
    let mut out = line.to_string();
    for prefix in [
        "std::string::",
        "alloc::string::",
        "std::vec::",
        "alloc::vec::",
        "std::option::",
        "core::option::",
        "chrono::datetime::",
        "chrono::offset::utc::",
    ] {
        out = out.replace(prefix, "");
    }
    out
}

#[test]
fn recorded_diagnostics_match_the_spec() {
    let required = required_lines();
    let strict = std::env::var_os("ORM_PG_REQUIRE").is_some();
    let mut failures = Vec::new();
    let mut checked = 0;

    for (probe, case) in CANONICAL {
        let Some(expected) = required.get(probe) else {
            failures.push(format!("{probe}: no required first line in SPEC §15"));
            continue;
        };
        let path = crate_dir().join("tests/ui").join(format!("{case}.stderr"));
        let recorded = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) if strict => {
                failures.push(format!("{probe}: {} is not recorded", path.display()));
                continue;
            }
            Err(_) => {
                eprintln!("proof PG: {probe} not recorded yet ({})", path.display());
                continue;
            }
        };
        checked += 1;
        let (message, lines) = first_diagnostic(&recorded);
        let message = stable_paths(&message);
        if &message != expected {
            failures.push(format!(
                "{probe}: first line is\n    {message}\n  SPEC §15 requires\n    {expected}"
            ));
        }
        if lines > MAX_LINES {
            failures.push(format!(
                "{probe}: diagnostic is {lines} lines, the limit is {MAX_LINES}"
            ));
        }
    }

    eprintln!(
        "proof PG: {checked} of {} probes checked against recordings",
        CANONICAL.len()
    );
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}
