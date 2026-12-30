//! `rustfmt` over the files a generator wrote, and no other file of the app.

use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    thread,
};

/// Formats the Rust files among `files`, which are below `root`.
///
/// Generated Rust comes out of templates, and a template cannot know where rustfmt breaks a line:
/// that depends on how long the name of the resource is. A new app runs `cargo fmt --check` in its
/// CI, so what a generator writes has to be as rustfmt leaves it.
///
/// A file that rustfmt cannot format, or an app without rustfmt, is left as it is: that is no
/// reason to fail a generation whose files are written.
pub fn files(root: &Path, files: &[String]) {
    let edition = edition(root);
    thread::scope(|scope| {
        for file in files {
            if Path::new(file).extension().is_some_and(|ext| ext == "rs") {
                let (path, edition) = (root.join(file), &edition);
                scope.spawn(move || format(&path, edition));
            }
        }
    });
}

/// `touched` without the files that were not as rustfmt leaves them before the run: whoever keeps
/// a file in an order of their own gets the new lines and no other change. `before` has the files
/// that were there.
pub(crate) fn kept_tidy(
    root: &Path,
    touched: Vec<String>,
    before: &BTreeMap<String, String>,
) -> Vec<String> {
    let edition = edition(root);
    let is_tidy = |file: &str| {
        let is_rust = Path::new(file).extension().is_some_and(|ext| ext == "rs");
        // rustfmt makes a line of an empty file, which has no layout to keep.
        let has_layout = |source: &&String| is_rust && !source.trim().is_empty();
        let Some(source) = before.get(file).filter(has_layout) else {
            return true;
        };
        let folder = root.join(file);
        folder
            .parent()
            .and_then(|folder| rustfmt(source, folder, &edition))
            .is_some_and(|formatted| formatted == *source)
    };
    let tidy: Vec<bool> = thread::scope(|scope| {
        // Every check starts before the first one is waited for.
        #[allow(clippy::needless_collect)]
        let checks: Vec<_> = touched
            .iter()
            .map(|file| scope.spawn(|| is_tidy(file)))
            .collect();
        checks
            .into_iter()
            .map(|check| check.join().unwrap_or(false))
            .collect()
    });
    let mut tidy = tidy.into_iter();
    touched
        .into_iter()
        .filter(|_| tidy.next().unwrap_or(false))
        .collect()
}

fn format(path: &Path, edition: &str) -> Option<()> {
    let source = fs::read_to_string(path).ok()?;
    let formatted = rustfmt(&source, path.parent()?, edition)?;
    (formatted != source)
        .then(|| fs::write(path, formatted).ok())
        .flatten()
}

/// `source` as rustfmt leaves it, with the settings that count in `folder`.
fn rustfmt(source: &str, folder: &Path, edition: &str) -> Option<String> {
    // Given a path, rustfmt also formats every module the file declares. It does not when it reads
    // the source, and looks for its settings from the folder it runs in.
    let mut rustfmt = Command::new("rustfmt")
        .args(["--edition", edition])
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // rustfmt reads all of it before it writes.
    let sent = rustfmt.stdin.take()?.write_all(source.as_bytes());
    let output = rustfmt.wait_with_output().ok()?;
    sent.ok()?;
    let formatted = String::from_utf8(output.stdout).ok()?;
    let formats = output.status.success() && (source.is_empty() || !formatted.is_empty());
    formats.then_some(formatted)
}

/// The edition of the app, which may be the one of its workspace.
fn edition(root: &Path) -> String {
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    root.ancestors()
        .filter_map(|folder| fs::read_to_string(folder.join("Cargo.toml")).ok())
        .find_map(|manifest| edition_in(&manifest))
        .unwrap_or_else(|| "2021".to_string())
}

fn edition_in(manifest: &str) -> Option<String> {
    manifest.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        let year = value.trim().strip_prefix('"')?.split('"').next()?;
        (key.trim() == "edition").then(|| year.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNTIDY: &str = "pub fn  a( ){}\n";

    #[test]
    fn only_the_files_named_are_formatted() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("Cargo.toml", "[package]\nedition = \"2024\"\n")
            .add(".rustfmt.toml", "max_width = 40\n")
            .add("src/jobs/mod.rs", "pub mod  mine;\npub mod  new;\n")
            .add("src/jobs/mine.rs", UNTIDY)
            .add(
                "src/jobs/new.rs",
                "pub fn a(one: String, two: String, three: String) {}\n",
            )
            .add("src/jobs/broken.rs", "pub fn  (\n")
            .add("page.html", UNTIDY)
            .create()
            .unwrap();
        let named = [
            "src/jobs/mod.rs",
            "src/jobs/new.rs",
            "src/jobs/broken.rs",
            "page.html",
        ];
        files(&tree.root, &named.map(ToString::to_string));

        let read = |file: &str| fs::read_to_string(tree.root.join(file)).unwrap();
        assert_eq!(read("src/jobs/mod.rs"), "pub mod mine;\npub mod new;\n");
        assert_eq!(read("src/jobs/mine.rs"), UNTIDY, "it is not a file named");
        // The settings of the app count.
        assert_eq!(
            read("src/jobs/new.rs"),
            "pub fn a(\n    one: String,\n    two: String,\n    three: String,\n) {\n}\n"
        );
        assert_eq!(read("src/jobs/broken.rs"), "pub fn  (\n");
        assert_eq!(read("page.html"), UNTIDY);
    }

    #[test]
    fn a_file_with_a_layout_of_its_own_keeps_it_and_an_empty_one_has_none() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("Cargo.toml", "[package]\nedition = \"2024\"\n")
            .create()
            .unwrap();
        let before = [
            ("untidy.rs", UNTIDY),
            ("tidy.rs", "mod a;\n"),
            ("empty.rs", ""),
        ]
        .map(|(file, source)| (file.to_string(), source.to_string()))
        .into();
        let touched = ["untidy.rs", "tidy.rs", "empty.rs", "new.rs"].map(ToString::to_string);
        assert_eq!(
            kept_tidy(&tree.root, touched.into(), &before),
            ["tidy.rs", "empty.rs", "new.rs"]
        );
    }

    #[test]
    fn the_edition_is_the_apps_or_its_workspaces() {
        let tree = tree_fs::TreeBuilder::default()
            .drop(true)
            .add("Cargo.toml", "[workspace.package]\nedition = \"2018\"\n")
            .add("app/Cargo.toml", "[package]\nedition.workspace = true\n")
            .add("own/Cargo.toml", "[package]\nedition = \"2024\" # new\n")
            .create()
            .unwrap();
        assert_eq!(edition(&tree.root.join("app")), "2018");
        assert_eq!(edition(&tree.root.join("own")), "2024");
    }
}
