//! Rebuilding the app from inside itself: the profile and paths `reload()` and
//! `runner` hand to cargo.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::{Error, Result};

const NOT_COMPILED: &str = "the app did not compile";

/// The running binary, read at start: after a rebuild the path the system
/// reports is the replaced file's.
#[derive(Debug, Clone)]
pub(super) struct Binary {
    path: PathBuf,
}

impl Binary {
    pub(super) fn current() -> Option<Self> {
        env::current_exe().ok().map(|path| Self { path })
    }

    fn dir(&self) -> &Path {
        self.path.parent().unwrap_or_else(|| Path::new("."))
    }

    /// `cargo build` in the profile this binary was built in.
    fn cargo_build(&self) -> Command {
        let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
        cargo.arg("build");
        // `cargo run` sets these for the app; a build script that watches one would run again, and
        // everything that depends on it would be built again.
        for (name, _) in env::vars_os() {
            if name.to_str().is_some_and(set_by_cargo_run) {
                cargo.env_remove(name);
            }
        }
        cargo.args(profile_args(self.dir()));
        cargo
    }

    /// Builds the binary again. Cargo prints its own errors.
    pub(super) fn rebuild(&self) -> Result<()> {
        let mut cargo = self.cargo_build();
        if let Some(name) = self.path.file_stem() {
            cargo.arg("--bin").arg(name);
        }
        run_cargo(cargo)
    }

    /// Builds `examples/<name>.rs` and returns the program. Cargo says where it
    /// is: not beside this binary when that was built into another folder.
    pub(super) fn build_example(&self, name: &str) -> Result<PathBuf> {
        let mut cargo = self.cargo_build();
        cargo.args(["--quiet", "--example", name]);
        cargo.arg("--message-format=json-render-diagnostics");
        let out = cargo.stderr(Stdio::inherit()).output()?;
        if !out.status.success() {
            return Err(Error::string(NOT_COMPILED));
        }
        built_example(&out.stdout, name)
            .ok_or_else(|| Error::string("cargo did not say where it put the program"))
    }

    /// Replaces this process with the rebuilt binary, same arguments. Returns
    /// only when that fails. The new console is told whether this one `refused`
    /// a line, for its exit status.
    #[cfg(unix)]
    pub(super) fn restart(&self, refused: bool) -> Error {
        use std::os::unix::process::CommandExt;
        crate::cli::output::release_stdout();
        let mut console = Command::new(&self.path);
        console.args(env::args_os().skip(1));
        if refused {
            console.env(crate::env_vars::CONSOLE_REFUSED, "1");
        }
        console.exec().into()
    }

    #[cfg(not(unix))]
    pub(super) fn restart(&self, _refused: bool) -> Error {
        Error::string("reload() cannot replace the running program here: start the console again")
    }
}

/// Whether `cargo run` sets the variable for the program it starts.
fn set_by_cargo_run(name: &str) -> bool {
    name.starts_with("CARGO_PKG_")
        || name.starts_with("CARGO_BIN_")
        || matches!(
            name,
            "CARGO_MANIFEST_DIR"
                | "CARGO_MANIFEST_PATH"
                | "CARGO_CRATE_NAME"
                | "CARGO_PRIMARY_PACKAGE"
        )
}

fn run_cargo(mut cargo: Command) -> Result<()> {
    let status = cargo.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::string(NOT_COMPILED))
    }
}

/// The program of the example `name` in cargo's JSON messages.
fn built_example(messages: &[u8], name: &str) -> Option<PathBuf> {
    String::from_utf8_lossy(messages)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["target"]["name"] == name)
        .find_map(|message| message["executable"].as_str().map(PathBuf::from))
}

/// The flags for the profile whose output directory is `dir`
/// (`target/release` is `--release`).
fn profile_args(dir: &Path) -> Vec<OsString> {
    match dir.file_name() {
        Some(name) if name == "release" => vec!["--release".into()],
        Some(name) if name != "debug" => vec!["--profile".into(), name.into()],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_names_the_folder_of_the_program() {
        let messages = concat!(
            r#"{"reason":"compiler-artifact","target":{"name":"app"},"executable":null}"#,
            "\n",
            r#"{"reason":"compiler-artifact","target":{"name":"script"},"executable":"/elsewhere/debug/examples/script"}"#,
            "\n",
            r#"{"reason":"build-finished","success":true}"#,
            "\n",
        );
        assert_eq!(
            built_example(messages.as_bytes(), "script"),
            Some(PathBuf::from("/elsewhere/debug/examples/script"))
        );
        assert_eq!(built_example(messages.as_bytes(), "app"), None);
    }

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
}
