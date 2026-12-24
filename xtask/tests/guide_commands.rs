//! The test commands and test paths the documents name exist.
//!
//! A guide says "run `cargo test -p loco-orm --test suite_a name`" or "see `tests/suite_a/x.rs`".
//! When tests move, cargo answers such a command with "no test target" or, for a filter that
//! matches nothing, with a green run of zero tests.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use cargo_metadata::MetadataCommand;
use regex::Regex;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Every tracked file that ends in one of `extensions`, without the ones that are a record of the
/// past or somebody else's text.
fn tracked(extensions: &[&str]) -> Vec<String> {
    const LEFT_OUT: [&str; 4] = ["research/", "loco-orm-corpus/", "evals/", "CHANGELOG.md"];
    let listed = Command::new("git")
        .args(["ls-files"])
        .current_dir(root())
        .output()
        .expect("git ls-files");
    String::from_utf8(listed.stdout)
        .expect("utf-8 paths")
        .lines()
        .filter(|file| extensions.iter().any(|end| file.ends_with(end)))
        .filter(|file| !LEFT_OUT.iter().any(|dir| file.starts_with(dir)))
        .filter(|file| root().join(file).is_file())
        .map(str::to_string)
        .collect()
}

/// The words of every `cargo test` command in `text` with its line, continuation lines joined.
fn test_commands(text: &str) -> Vec<(usize, Vec<String>)> {
    let command =
        Regex::new(r"cargo(?:\.sh)?(?: \+\S+)? (?:test|nextest run) ([^`|&;#)\n]*)").unwrap();
    let joined = Regex::new(r"\\\n\s*")
        .unwrap()
        .replace_all(text, " ")
        .into_owned();
    command
        .captures_iter(&joined)
        .map(|found| {
            let line = joined[..found.get(0).unwrap().start()]
                .lines()
                .count()
                .max(1);
            let words = found[1].split_whitespace().map(str::to_string).collect();
            (line, words)
        })
        .collect()
}

struct Named {
    packages: Vec<String>,
    tests: Vec<String>,
    /// What comes after the last `--test x`, up to `--`.
    filter: Option<String>,
}

/// What a command names, or `None` when one of the words is a placeholder.
fn named(words: &[String]) -> Option<Named> {
    let plain = |word: &str| {
        word.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ':'))
    };
    let mut found = Named {
        packages: Vec::new(),
        tests: Vec::new(),
        filter: None,
    };
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--" => break,
            "-p" | "--package" => found.packages.push(words.next()?.clone()),
            "--test" => found.tests.push(words.next()?.clone()),
            "--features" | "--manifest-path" | "--target" | "--profile" | "-j" | "--bin"
            | "--exclude" | "--example" | "--bench" => {
                words.next()?;
            }
            flag if flag.starts_with('-') => {}
            filter => found.filter = Some(filter.to_string()),
        }
    }
    let mut all = found
        .packages
        .iter()
        .chain(&found.tests)
        .chain(&found.filter);
    all.all(|word| plain(word)).then_some(found)
}

/// Every `.rs` file under the folder of the test target at `source`, as one text with the paths.
fn target_text(source: &Path) -> String {
    let mut text = String::new();
    let mut open = vec![
        if source.file_name().is_some_and(|name| name == "main.rs") {
            source.parent().unwrap().to_path_buf()
        } else {
            source.to_path_buf()
        },
    ];
    // `tests/suite_a.rs` with `#[path]` or `mod` files beside it in `tests/suite_a/`.
    let beside = source.with_extension("");
    if beside.is_dir() {
        open.push(beside);
    }
    while let Some(path) = open.pop() {
        if path.is_dir() {
            open.extend(
                fs::read_dir(path)
                    .unwrap()
                    .map(|entry| entry.unwrap().path()),
            );
        } else if path.extension().is_some_and(|end| end == "rs") {
            let _ = writeln!(text, "{}", path.with_extension("").display());
            text.push_str(&fs::read_to_string(path).unwrap());
        }
    }
    text
}

#[test]
fn a_command_is_read_across_lines() {
    let found = test_commands("a\n`cargo test -p x --test y \\\n   some_filter -- --nocapture`\n");
    assert_eq!(found.len(), 1);
    let named = named(&found[0].1).unwrap();
    assert_eq!(named.packages, ["x"]);
    assert_eq!(named.tests, ["y"]);
    assert_eq!(named.filter.as_deref(), Some("some_filter"));
}

#[test]
fn every_test_command_names_tests_that_exist() {
    let metadata = MetadataCommand::new()
        .manifest_path(root().join("Cargo.toml"))
        .no_deps()
        .exec()
        .unwrap();
    let mut targets: BTreeMap<(&str, &str), &Path> = BTreeMap::new();
    for package in &metadata.packages {
        for target in package.targets.iter().filter(|target| target.is_test()) {
            targets.insert(
                (package.name.as_str(), target.name.as_str()),
                target.src_path.as_std_path(),
            );
        }
    }
    let packages: BTreeSet<&str> = targets.keys().map(|(package, _)| *package).collect();
    let (mut wrong, mut checked) = (Vec::new(), 0);
    for file in tracked(&[".md", ".sh", ".yml", ".rs", ".py"]) {
        // This file's own examples.
        if file == "xtask/tests/guide_commands.rs" {
            continue;
        }
        let Ok(text) = fs::read_to_string(root().join(&file)) else {
            continue;
        };
        for (line, words) in test_commands(&text) {
            let Some(command) = named(&words) else {
                continue;
            };
            // Without `-p` the command is for the reader's own app.
            let [package] = command.packages.as_slice() else {
                continue;
            };
            if !packages.contains(package.as_str()) {
                continue;
            }
            checked += 1;
            let mut texts = String::new();
            for test in &command.tests {
                match targets.get(&(package.as_str(), test.as_str())) {
                    Some(source) => texts.push_str(&target_text(source)),
                    None => wrong.push(format!(
                        "{file}:{line}: {package} has no test target `{test}`"
                    )),
                }
            }
            if let (Some(filter), false) = (&command.filter, texts.is_empty()) {
                if !filter.split("::").all(|part| texts.contains(part)) {
                    wrong.push(format!("{file}:{line}: `{filter}` matches no test"));
                }
            }
        }
    }
    assert!(checked > 10, "only {checked} commands found");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn every_test_file_the_orm_guide_names_exists() {
    let path =
        Regex::new(r"`((?:loco-orm(?:-conformance)?/)?tests/[\w/.-]+\.rs)(?::\d+)?`").unwrap();
    let (mut wrong, mut checked) = (Vec::new(), 0);
    for file in tracked(&[".md"]) {
        if !file.starts_with("loco-orm/") {
            continue;
        }
        let text = fs::read_to_string(root().join(&file)).unwrap();
        for (line, text) in text.lines().enumerate() {
            for found in path.captures_iter(text) {
                checked += 1;
                let named = &found[1];
                let place = if named.starts_with("tests/") {
                    root().join("loco-orm").join(named)
                } else {
                    root().join(named)
                };
                if !place.is_file() {
                    wrong.push(format!("{file}:{}: {}", line + 1, named));
                }
            }
        }
    }
    assert!(checked > 10, "only {checked} paths found");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
