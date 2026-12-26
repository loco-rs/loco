//! What `reload()` and `runner` have cargo build, on top of
//! `crate::cli::rebuild`.

use std::{
    env,
    path::PathBuf,
    process::{Command, Stdio},
};

pub(super) use crate::cli::rebuild::Binary;
use crate::{Error, Result};

const NOT_COMPILED: &str = "the app did not compile";

impl Binary {
    /// Builds the binary again. Cargo prints its own errors.
    pub(super) fn rebuild(&self) -> Result<()> {
        let mut cargo = self.cargo_build();
        cargo.arg("--bin").arg(self.name());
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
}
