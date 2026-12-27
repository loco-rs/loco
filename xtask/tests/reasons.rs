//! A lint turned off for a whole crate says why.
//!
//! `#![allow(..)]` at the top of a crate silences the lint in code nobody has written yet, so the
//! next reader has to be able to tell whether the reason still holds. The reason is the
//! attribute's `reason = ".."`, or a comment right above it.

use std::path::Path;

use cargo_metadata::MetadataCommand;
use regex::Regex;

/// Each `#![allow(..)]` of `source` that gives no reason, as `line: lints`.
fn without_reason(source: &str) -> Vec<String> {
    let attribute = Regex::new(r"(?ms)^#!\[(?:allow|expect)\((.*?)\)\]").unwrap();
    attribute
        .captures_iter(source)
        .filter_map(|found| {
            let start = found.get(0).unwrap().start();
            let before = &source[..start];
            let above = before.lines().last().unwrap_or_default().trim_start();
            let commented = above.starts_with("//") && !above.starts_with("//!");
            let lints = found[1].split_whitespace().collect::<Vec<_>>().join(" ");
            (!commented && !lints.contains("reason ="))
                .then(|| format!("{}: {lints}", before.lines().count() + 1))
        })
        .collect()
}

#[test]
fn a_reason_is_an_argument_or_a_comment_above() {
    assert!(without_reason("#![allow(dead_code, reason = \"generated\")]\n").is_empty());
    assert!(without_reason("// Generated.\n#![allow(dead_code)]\n").is_empty());
    assert_eq!(
        without_reason("//! A crate.\n#![allow(\n    dead_code,\n    missing_docs\n)]\n"),
        ["2: dead_code, missing_docs"]
    );
}

#[test]
fn every_crate_level_allow_has_a_reason() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut missing = Vec::new();
    for manifest in [
        "Cargo.toml",
        "loco-new/Cargo.toml",
        "loco-orm-bench/Cargo.toml",
    ] {
        let metadata = MetadataCommand::new()
            .manifest_path(root.join(manifest))
            .no_deps()
            .exec()
            .unwrap();
        for target in metadata
            .packages
            .iter()
            .flat_map(|package| &package.targets)
        {
            let source = std::fs::read_to_string(&target.src_path).unwrap();
            missing.extend(
                without_reason(&source)
                    .into_iter()
                    .map(|found| format!("{}:{found}", target.src_path)),
            );
        }
    }
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "no reason given:\n{}",
        missing.join("\n")
    );
}
