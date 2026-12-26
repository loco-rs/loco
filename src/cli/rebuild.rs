//! Building the app again from inside itself.
//!
//! A development build leaves the console out, so `console`, `eval` and
//! `runner` build the app with it on first use and hand over to the new
//! program ([`hand_over`]). Cargo keeps the two programs side by side: only
//! the link in `target/debug` changes hands, and neither is compiled again
//! for the other. `reload()` and `runner` build with the same arguments.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde_json::Value;

/// The running program and where cargo built it.
#[derive(Debug, Clone)]
pub(crate) struct Binary {
    pub(crate) path: PathBuf,
}

/// The package a program was built from.
struct App {
    manifest: PathBuf,
    /// Where cargo runs, when that is not this folder.
    dir: Option<PathBuf>,
    /// The feature of the app that turns `loco-rs/console` on.
    console: Option<String>,
    /// The names of all its features.
    features: Vec<String>,
    /// What it calls `loco-rs`.
    loco: String,
}

/// A program of this app that cargo keeps, with the app's features it has on.
struct Built {
    program: PathBuf,
    features: Vec<String>,
}

impl Binary {
    /// Read at start: after a build, the path the system reports is that of the
    /// replaced file.
    pub(crate) fn current() -> Option<Self> {
        let path = env::current_exe().ok()?;
        // Linux says so when another build has replaced the file.
        let path = path
            .to_str()
            .and_then(|path| path.strip_suffix(" (deleted)"))
            .map(PathBuf::from)
            .unwrap_or(path);
        Some(Self { path })
    }

    /// The name of the bin target.
    pub(crate) fn name(&self) -> String {
        self.path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// `target/debug`.
    fn dir(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new("."))
    }

    /// Cargo's target folder, and the target triple when the program was built
    /// for one by name (`target/<triple>/debug`).
    fn target(&self) -> Option<(&Path, Option<String>)> {
        let is_target = |dir: &&Path| dir.join("CACHEDIR.TAG").is_file();
        let above = self.dir().parent()?;
        if is_target(&above) {
            return Some((above, None));
        }
        let triple = above.file_name()?.to_string_lossy().into_owned();
        above
            .parent()
            .filter(is_target)
            .map(|target| (target, Some(triple)))
    }

    /// The package this program was built from: that of this folder, or the one
    /// `cargo run` named, or the one the target folder is in.
    fn app(&self) -> Option<App> {
        let name = self.name();
        let here = App::find(None, &name);
        let Some((target, _)) = self.target() else {
            return here.map(|(app, _)| app);
        };
        let same = |dir: &Path| fs::canonicalize(dir).ok() == fs::canonicalize(target).ok();
        if let Some((app, _)) = here.filter(|(_, its_target)| same(its_target)) {
            return Some(app);
        }
        env::var_os("CARGO_MANIFEST_DIR")
            .map(PathBuf::from)
            .as_deref()
            .into_iter()
            .chain(target.parent())
            .find_map(|dir| App::find(Some(dir), &name))
            .map(|(app, _)| app)
    }

    /// `cargo build` as this program was built (its profile, target folder and
    /// features), with the console on.
    pub(crate) fn cargo_build(&self) -> Command {
        let mut cargo = cargo();
        cargo.arg("build").args(profile_args(self.dir()));
        if let Some(app) = self.app() {
            self.like_this_one(&mut cargo, &app);
        }
        cargo
    }

    fn like_this_one(&self, cargo: &mut Command, app: &App) {
        cargo.arg("--manifest-path").arg(&app.manifest);
        if let Some(dir) = &app.dir {
            cargo.current_dir(dir);
        }
        if let Some((target, triple)) = self.target() {
            cargo.arg("--target-dir").arg(target);
            if let Some(triple) = triple {
                cargo.arg("--target").arg(triple);
            }
        }
        // Unknown when cargo keeps its records in another way than this reads:
        // then the app's default features have to do.
        let mut features = Vec::new();
        if let Some(on) = running(&self.built()) {
            cargo.arg("--no-default-features");
            features.extend(on.iter().filter(|on| app.features.contains(on)).cloned());
        }
        features.extend(app.console.clone());
        // Turned on for this build alone, as in `--features loco-rs/embedded-assets`.
        features.extend(
            LOCO_FEATURES
                .iter()
                .filter(|(_, on)| *on)
                .map(|(feature, _)| format!("{}/{feature}", app.loco)),
        );
        features.sort();
        features.dedup();
        cargo.arg("--features").arg(features.join(","));
    }

    /// The programs with this one's name that cargo has built in this profile.
    /// Cargo keeps each with a record of its features, `target/debug/<name>`
    /// being a link to the last one asked for.
    fn built(&self) -> Vec<Built> {
        let record = format!("bin-{}.json", self.name());
        let program = format!(
            "{}{}",
            self.name().replace('-', "_"),
            env::consts::EXE_SUFFIX
        );
        let mut built = Vec::new();
        // build/<package>/<hash>/{fingerprint/<record>,out/<program>}
        for package in folders(&self.dir().join("build")) {
            for unit in folders(&package) {
                built.push((
                    unit.join("fingerprint").join(&record),
                    unit.join("out").join(&program),
                ));
            }
        }
        // Older cargo: .fingerprint/<package>-<hash>/<record>, deps/<program>-<hash>
        for unit in folders(&self.dir().join(".fingerprint")) {
            let unit_name = unit.file_name().unwrap_or_default().to_string_lossy();
            if let Some((_, hash)) = unit_name.rsplit_once('-') {
                let program = format!(
                    "{}-{hash}{}",
                    self.name().replace('-', "_"),
                    env::consts::EXE_SUFFIX
                );
                built.push((unit.join(&record), self.dir().join("deps").join(program)));
            }
        }
        built
            .into_iter()
            .filter(|(_, program)| program.is_file())
            .filter_map(|(record, program)| {
                Some(Built {
                    program,
                    features: features_in(&fs::read(record).ok()?)?,
                })
            })
            .collect()
    }
}

/// The features of the app that the running program has on.
fn running(built: &[Built]) -> Option<&[String]> {
    // The path may lead to another program by now; Linux still has this one.
    let this = Path::new("/proc/self/exe");
    let this = if this.exists() {
        this.to_path_buf()
    } else {
        env::current_exe().ok()?
    };
    built
        .iter()
        .find(|built| same_file(&this, &built.program))
        .map(|built| built.features.as_slice())
}

/// Whether two paths are links to one file, or where cargo had to copy it, have
/// the same bytes.
fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(a_is), Ok(b_is)) = (fs::metadata(a), fs::metadata(b)) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (a_is.dev(), a_is.ino()) == (b_is.dev(), b_is.ino()) {
            return true;
        }
    }
    a_is.len() == b_is.len()
        && matches!((fs::read(a), fs::read(b)), (Ok(a_has), Ok(b_has)) if a_has == b_has)
}

/// The `features` of one of cargo's records, a list printed into a string.
fn features_in(record: &[u8]) -> Option<Vec<String>> {
    let record: Value = serde_json::from_slice(record).ok()?;
    serde_json::from_str(record["features"].as_str()?).ok()
}

fn folders(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.is_dir())
        .collect()
}

impl App {
    /// The package with the bin target `bin` in the workspace of `dir` (this
    /// folder when `None`), and its target folder.
    fn find(dir: Option<&Path>, bin: &str) -> Option<(Self, PathBuf)> {
        let mut cargo = cargo();
        cargo.args(["metadata", "--no-deps", "--format-version", "1"]);
        if let Some(dir) = dir {
            cargo.current_dir(dir);
        }
        let out = cargo.output().ok().filter(|out| out.status.success())?;
        let workspace: Value = serde_json::from_slice(&out.stdout).ok()?;
        let app = Self::in_workspace(&workspace, bin, dir)?;
        Some((app, workspace["target_directory"].as_str()?.into()))
    }

    fn in_workspace(workspace: &Value, bin: &str, dir: Option<&Path>) -> Option<Self> {
        let has_bin = |package: &&Value| {
            package["targets"].as_array().is_some_and(|targets| {
                targets.iter().any(|target| {
                    target["name"] == bin
                        && target["kind"]
                            .as_array()
                            .is_some_and(|kinds| kinds.iter().any(|kind| kind == "bin"))
                })
            })
        };
        let package = workspace["packages"].as_array()?.iter().find(has_bin)?;
        let loco = package["dependencies"]
            .as_array()?
            .iter()
            .find(|dependency| dependency["name"] == "loco-rs")
            .and_then(|loco| loco["rename"].as_str())
            .unwrap_or("loco-rs");
        let features = package["features"].as_object()?;
        let names = || features.keys().cloned();
        // `console` when there is a choice.
        let mut candidates: Vec<String> = names().collect();
        candidates.sort_by_key(|name| name != "console");
        Some(Self {
            manifest: package["manifest_path"].as_str()?.into(),
            dir: dir.map(Path::to_path_buf),
            console: candidates
                .into_iter()
                .find(|name| turns_on(features, name, &format!("{loco}/console"), &mut vec![])),
            features: names().collect(),
            loco: loco.to_string(),
        })
    }
}

/// Whether the feature `name` turns `wanted` on, by itself or through others.
fn turns_on(
    features: &serde_json::Map<String, Value>,
    name: &str,
    wanted: &str,
    seen: &mut Vec<String>,
) -> bool {
    if seen.iter().any(|before| before == name) {
        return false;
    }
    seen.push(name.to_string());
    features
        .get(name)
        .and_then(Value::as_array)
        .is_some_and(|parts| {
            parts
                .iter()
                .filter_map(Value::as_str)
                .any(|part| part == wanted || turns_on(features, part, wanted, seen))
        })
}

/// The cargo that ran this program, or the one on the path.
///
/// `cargo run` adds the variables it sets for build scripts. A build script
/// that watches one would run again for this build, and once more for the next
/// `cargo run`, so they are taken out.
fn cargo() -> Command {
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    for (name, _) in env::vars_os() {
        let known = name.to_string_lossy();
        if [
            "CARGO_PKG_",
            "CARGO_MANIFEST_",
            "CARGO_BIN_",
            "CARGO_CRATE_",
        ]
        .iter()
        .any(|prefix| known.starts_with(prefix))
            || known == "CARGO_PRIMARY_PACKAGE"
        {
            cargo.env_remove(&name);
        }
    }
    cargo
}

/// The flags for the profile whose output directory is `dir`
/// (`target/release` is `--release`).
fn profile_args(dir: &Path) -> Vec<std::ffi::OsString> {
    match dir.file_name() {
        Some(name) if name == "release" => vec!["--release".into()],
        Some(name) if name != "debug" => vec!["--profile".into(), name.into()],
        _ => vec![],
    }
}

/// The features of `loco-rs`, and whether this program has them. `console` is
/// the one to add.
const LOCO_FEATURES: &[(&str, bool)] = &[
    ("sqlite", cfg!(feature = "sqlite")),
    ("postgres", cfg!(feature = "postgres")),
    ("auth", cfg!(feature = "auth")),
    ("oauth", cfg!(feature = "oauth")),
    ("mailer", cfg!(feature = "mailer")),
    ("redis", cfg!(feature = "redis")),
    ("http2", cfg!(feature = "http2")),
    ("storage-s3", cfg!(feature = "storage-s3")),
    ("storage-azure", cfg!(feature = "storage-azure")),
    ("storage-gcs", cfg!(feature = "storage-gcs")),
    ("storage_opendal", cfg!(feature = "storage_opendal")),
    ("notifications", cfg!(feature = "notifications")),
    ("embedded-assets", cfg!(feature = "embedded-assets")),
    ("compression-full", cfg!(feature = "compression-full")),
    ("cli", cfg!(feature = "cli")),
];

#[cfg(not(feature = "console"))]
pub(super) use without::hand_over;

/// What the three commands do in a program without the console.
#[cfg(not(feature = "console"))]
mod without {
    use std::{
        env,
        process::{Command, Stdio},
    };

    use super::Binary;
    use crate::{cli::output::CliError, env_vars, say::say_err};

    /// How often a command builds the app before it gives up. More than once,
    /// because another `cargo` can put a program without the console back
    /// before this one has started the new one.
    const TRIES: u32 = 3;

    /// Builds the app with the console and lets that program run `command`, with
    /// the arguments, folder, environment and streams of this one. Returns only
    /// when that fails.
    pub(in crate::cli) fn hand_over(command: &str) -> CliError {
        // A release is what somebody built it to be, and may be far from its sources.
        if !cfg!(debug_assertions) {
            return not_built_in(command);
        }
        let Some(binary) = Binary::current() else {
            return not_built_in(command);
        };
        let Some(app) = binary.target().and_then(|_| binary.app()) else {
            return not_built_in(command);
        };
        let Some(console) = &app.console else {
            return CliError::usage(
                "feature_off",
                format!("`{command}` needs a `console` feature, which this app does not have"),
            )
            .hint(format!(
                "add `console = [\"{}/console\"]` under `[features]` in {}",
                app.loco,
                app.manifest.display()
            ));
        };
        let tries = tries();
        if tries >= TRIES {
            return CliError::new(
                "console_missing",
                format!("the app has no `{command}`, though it was built with `{console}`"),
            )
            .hint("run the command again when no other cargo is building the app");
        }

        if !binary.built().iter().any(|b| b.features.contains(console)) {
            say_err!(
                "`{command}` is not in a development build: building the app with it, this \
                 first time only"
            );
        }
        let aside = Aside::move_away(&binary);
        let mut cargo = binary.cargo_build();
        cargo.arg("--bin").arg(binary.name());
        // Standard input and output are the command's.
        let built = cargo.stdin(Stdio::null()).stdout(Stdio::null()).status();
        if !built.is_ok_and(|status| status.success()) {
            aside.put_back();
            return CliError::new(
                "build_failed",
                format!("`{command}` needs the app built with `{console}`, and that build failed"),
            )
            .hint("cargo printed why above");
        }

        let mut program = Command::new(&binary.path);
        program.args(env::args_os().skip(1)).env(
            env_vars::CONSOLE_BUILT,
            format!("{}:{}", std::process::id(), tries + 1),
        );
        let failed = become_program(&mut program);
        CliError::new(
            "console_missing",
            format!("cannot start {}: {failed}", binary.path.display()),
        )
    }

    fn not_built_in(command: &str) -> CliError {
        CliError::usage(
            "feature_off",
            format!("`{command}` is not built into this program"),
        )
        .hint("build it in with `cargo build --release --features console`")
    }

    /// How many builds have led to this program. On Unix it keeps its process
    /// id, which tells it from one that only inherited the variable.
    fn tries() -> u32 {
        let value = env::var(env_vars::CONSOLE_BUILT).unwrap_or_default();
        value
            .split_once(':')
            .filter(|(id, _)| cfg!(not(unix)) || *id == std::process::id().to_string())
            .and_then(|(_, tries)| tries.parse().ok())
            .unwrap_or(0)
    }

    #[cfg(unix)]
    fn become_program(program: &mut Command) -> std::io::Error {
        use std::os::unix::process::CommandExt;
        crate::cli::output::release_stdout();
        program.exec()
    }

    /// Windows has no `exec`: this one waits, and leaves Ctrl-C to the other.
    #[cfg(not(unix))]
    fn become_program(program: &mut Command) -> std::io::Error {
        tokio::spawn(async { while tokio::signal::ctrl_c().await.is_ok() {} });
        match program.status() {
            Ok(status) => std::process::exit(status.code().unwrap_or(1)),
            Err(error) => error,
        }
    }

    /// Windows does not let cargo replace a running program, but a new name for
    /// it is fine.
    struct Aside(Option<(std::path::PathBuf, std::path::PathBuf)>);

    impl Aside {
        fn move_away(binary: &Binary) -> Self {
            if cfg!(not(windows)) {
                return Self(None);
            }
            let old = format!("{}.old", binary.name());
            // Those of commands that have ended; the others are in use, and stay.
            for entry in std::fs::read_dir(binary.dir())
                .into_iter()
                .flatten()
                .flatten()
            {
                if entry.file_name().to_string_lossy().starts_with(&old) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
            let aside = binary.dir().join(format!("{old}{}", std::process::id()));
            Self(
                std::fs::rename(&binary.path, &aside)
                    .is_ok()
                    .then(|| (binary.path.clone(), aside)),
            )
        }

        fn put_back(self) {
            if let Some((path, aside)) = self.0 {
                let _ = std::fs::rename(aside, path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_follows_the_output_directory() {
        assert!(profile_args(Path::new("/app/target/debug")).is_empty());
        assert_eq!(
            profile_args(Path::new("/app/target/release")),
            ["--release"]
        );
        assert_eq!(
            profile_args(Path::new("/app/target/dist")),
            ["--profile", "dist"]
        );
    }

    /// `--features loco-rs/<one>` has to reach the second build whichever it is.
    #[test]
    fn every_feature_of_loco_is_listed() {
        let manifest = include_str!("../Cargo.toml");
        let (_, features) = manifest.split_once("\n[features]\n").unwrap();
        let (features, _) = features.split_once("\n[").unwrap();
        let mut declared: Vec<_> = features
            .lines()
            .filter(|line| !line.starts_with(['#', ' ', ']']))
            .filter_map(|line| Some(line.split_once('=')?.0.trim()))
            .filter(|name| !["default", "console"].contains(name))
            .collect();
        let mut listed: Vec<_> = LOCO_FEATURES.iter().map(|(name, _)| *name).collect();
        declared.sort_unstable();
        listed.sort_unstable();
        assert_eq!(listed, declared);
    }

    #[test]
    fn a_record_of_cargo_names_the_features() {
        let record = br#"{"rustc":1,"features":"[\"a\", \"default\"]","target":2}"#;
        assert_eq!(features_in(record).unwrap(), ["a", "default"]);
        assert!(features_in(b"{}").is_none());
    }

    /// A workspace with one member per way of naming the feature.
    fn console_of(features: Value, rename: Option<&str>) -> Option<String> {
        let workspace = serde_json::json!({ "packages": [
            { "targets": [{ "name": "blog", "kind": ["lib"] }] },
            {
                "manifest_path": "/shop/Cargo.toml",
                "targets": [{ "name": "shop", "kind": ["lib"] }, { "name": "blog", "kind": ["bin"] }],
                "dependencies": [{ "name": "loco-rs", "rename": rename }],
                "features": features,
            },
        ]});
        let app = App::in_workspace(&workspace, "blog", None).unwrap();
        assert_eq!(app.manifest, Path::new("/shop/Cargo.toml"));
        app.console
    }

    #[test]
    fn the_console_feature_is_the_one_that_turns_it_on() {
        let json = |text: &str| serde_json::from_str(text).unwrap();
        for (features, rename, expected) in [
            (
                r#"{"all":["console"],"console":["loco-rs/console"]}"#,
                None,
                Some("console"),
            ),
            (r#"{"repl":["loco-rs/console"]}"#, None, Some("repl")),
            (
                r#"{"console":["loco/console"]}"#,
                Some("loco"),
                Some("console"),
            ),
            (
                r#"{"a":["b"],"b":["a"],"dev":["tools"],"tools":["loco-rs/console"]}"#,
                None,
                Some("dev"),
            ),
            (r#"{"console":[]}"#, None, None),
            (r"{}", None, None),
        ] {
            assert_eq!(
                console_of(json(features), rename).as_deref(),
                expected,
                "{features}"
            );
        }
    }
}
