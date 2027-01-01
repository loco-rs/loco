//! What goes to crates.io: the crates meant for it, without test code or notes to ourselves.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use cargo_metadata::MetadataCommand;
use regex::Regex;

/// The folder of every crate that is published.
const PUBLISHED: [&str; 9] = [
    ".",
    "loco-gen",
    "loco-inflector",
    "loco-macros",
    "loco-new",
    "loco-orm",
    "loco-orm-macros",
    "loco-orm-sqlite-ffi",
    "src",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .unwrap()
}

/// The files `cargo package` puts in the crate at `dir`, relative to it.
fn packaged(dir: &str) -> Vec<String> {
    let listed = Command::new(env!("CARGO"))
        .args(["package", "--list", "--allow-dirty"])
        .current_dir(root().join(dir))
        .output()
        .unwrap();
    assert!(
        listed.status.success(),
        "{dir}: {}",
        String::from_utf8_lossy(&listed.stderr)
    );
    String::from_utf8(listed.stdout)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The modules `source`, the file `path`, declares for tests only: the places their file may be.
fn test_modules(path: &str, source: &str) -> Vec<String> {
    let declared = Regex::new(
        r"(?m)^#\[cfg\((?:test|all\(test\b[^\]]*)\)\]\s*\n(?:#\[[^\]]*\]\s*\n)*(?:pub(?:\([^)]*\))? )?mod (\w+);",
    )
    .unwrap();
    let path = Path::new(path);
    let stem = path.file_stem().unwrap().to_str().unwrap();
    let dir = if matches!(stem, "mod" | "lib" | "main") {
        path.parent().unwrap().to_path_buf()
    } else {
        path.with_extension("")
    };
    declared
        .captures_iter(source)
        .flat_map(|found| {
            let module = dir.join(&found[1]);
            [module.with_extension("rs"), module.join("mod.rs")]
        })
        .map(|file| file.to_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_test_module_is_found() {
    let source = "#[cfg(test)]\nmod a;\n#[cfg(all(test, feature = \"x\"))]\npub mod b;\nmod c;\n";
    assert_eq!(
        test_modules("src/d/mod.rs", source),
        [
            "src/d/a.rs",
            "src/d/a/mod.rs",
            "src/d/b.rs",
            "src/d/b/mod.rs"
        ]
    );
    assert_eq!(test_modules("src/d.rs", source)[0], "src/d/a.rs");
}

#[test]
fn only_the_crates_meant_for_it_can_be_published() {
    let mut published = BTreeSet::new();
    for manifest in [
        "Cargo.toml",
        "loco-new/Cargo.toml",
        "loco-orm-bench/Cargo.toml",
    ] {
        let metadata = MetadataCommand::new()
            .manifest_path(root().join(manifest))
            .no_deps()
            .exec()
            .unwrap();
        for package in metadata.packages {
            // `publish = false` is an empty list of registries.
            if package.publish.as_ref().is_none_or(|to| !to.is_empty()) {
                let dir = package.manifest_path.parent().unwrap();
                let dir = dir.strip_prefix(root()).unwrap().to_string();
                published.insert(if dir.is_empty() { ".".into() } else { dir });
            }
        }
    }
    assert_eq!(published, PUBLISHED.map(String::from).into());
}

#[test]
fn a_package_has_no_test_only_file_and_no_note_to_ourselves() {
    let note =
        Regex::new(r"SPEC §|\b(?:TODO|FIXME|XXX)\b|REVIEW\(|[Cc]onformance (?:harness|stand-in)")
            .unwrap();
    let mut wrong = Vec::new();
    for dir in PUBLISHED {
        let files = packaged(dir);
        for file in &files {
            // A template's TODO is for the reader of the generated file.
            let folder = match dir {
                "." => "facade/",
                "src" => "",
                _ => "src/",
            };
            let source = file.starts_with(folder) && file.ends_with(".rs");
            if !source {
                continue;
            }
            let text = fs::read_to_string(root().join(dir).join(file)).unwrap();
            for (line, text) in text.lines().enumerate() {
                if note.is_match(text) {
                    wrong.push(format!("{dir}/{file}:{}: {}", line + 1, text.trim()));
                }
            }
            for test_file in test_modules(file, &text) {
                if files.contains(&test_file) {
                    wrong.push(format!("{dir}/{test_file}: only tests use it"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Tracked files, without the records of the ORM's development and the recorded Rails results.
#[test]
fn no_file_names_a_path_of_one_machine() {
    let listed = Command::new("git")
        .args(["grep", "-nIE", "/home/user|/Users/[a-z]+/", "--", "."])
        .args([
            ":!research",
            ":!scripts/orm",
            ":!loco-orm-conformance/oracle",
        ])
        .arg(":!xtask/tests/packages.rs")
        .current_dir(root())
        .output()
        .unwrap();
    let found = String::from_utf8_lossy(&listed.stdout);
    assert!(found.is_empty(), "{found}");
}

#[test]
fn every_path_of_the_notices_exists() {
    let row = Regex::new(r"(?m)^\| (`[^|]*`) \|").unwrap();
    let named = Regex::new("`([^`]+)`").unwrap();
    let text = ["", "loco-orm-conformance/"]
        .map(|dir| fs::read_to_string(root().join(format!("{dir}THIRD-PARTY-NOTICES.md"))).unwrap())
        .concat();
    let mut checked = 0;
    for path in row.captures_iter(&text).flat_map(|row| {
        named
            .captures_iter(row.get(1).unwrap().as_str())
            .collect::<Vec<_>>()
    }) {
        checked += 1;
        // `{a,b}` is the shell's; a git glob takes one name at a time.
        let paths = path[1].split_once('{').map_or_else(
            || vec![path[1].to_string()],
            |(before, rest)| {
                let (names, after) = rest.split_once('}').unwrap();
                names
                    .split(',')
                    .map(|name| format!("{before}{name}{after}"))
                    .collect()
            },
        );
        for mut path in paths {
            if path.ends_with('/') {
                path.push('*');
            }
            let listed = Command::new("git")
                .args(["ls-files", "--", &path])
                .current_dir(root())
                .output()
                .unwrap();
            assert!(!listed.stdout.is_empty(), "{path} is not in the repository");
        }
    }
    assert!(checked > 15, "only {checked} paths found");
}
