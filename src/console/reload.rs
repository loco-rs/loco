//! Rebuilding the app from inside itself: the profile and paths `reload()` and
//! `runner` hand to cargo.

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{Error, Result};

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

    /// Builds `examples/<name>.rs` and returns the program.
    pub(super) fn build_example(&self, name: &str) -> Result<PathBuf> {
        let mut cargo = self.cargo_build();
        cargo.args(["--quiet", "--example", name]);
        run_cargo(cargo)?;
        let mut file = OsString::from(name);
        file.push(env::consts::EXE_SUFFIX);
        Ok(self.dir().join("examples").join(file))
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

fn run_cargo(mut cargo: Command) -> Result<()> {
    let status = cargo.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::string("the app did not compile"))
    }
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
