//! `cargo loco runner file.rs`: full Rust with `ctx` and `db` in scope,
//! compiled as an example of the app (Rails' `bin/rails runner`).

use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};

use super::reload::Binary;
use futures_util::future::BoxFuture;

use crate::{
    app::{
        object::{hooks_of, AnyApp},
        AppContext, Hooks,
    },
    cli::output::CliError,
    env_vars,
    environment::{resolve_from_env, Environment},
    logger, Error, Result,
};

/// Runs `script` with the app's context, its database in scope and the
/// arguments after the file. What a `cargo loco runner` program's `main` calls.
///
/// # Errors
///
/// When the app does not start, or the script's own error.
pub async fn run_script<H: Hooks>(
    script: impl AsyncFnOnce(&AppContext, &[String]) -> Result<()>,
) -> Result<()> {
    let ctx = script_context(hooks_of::<H>()).await?;
    let args: Vec<String> = env::args().skip(1).collect();
    let result = ctx.db_scope(|| script(&ctx, &args)).await;
    crate::bgworker::in_process::finish().await;
    result
}

fn script_context(hooks: AnyApp) -> BoxFuture<'static, Result<AppContext>> {
    Box::pin(async move {
        let environment: Environment = resolve_from_env().into();
        let config = hooks.load_config(&environment).await?;
        let ctx = crate::boot::create_context_of(hooks, &environment, config).await?;
        if !hooks.init_logger(&ctx)? {
            logger::init_of(hooks, &ctx.config.logger)?;
        }
        crate::cli::output::end_on_closed_pipe();
        Ok(ctx)
    })
}

/// Compiles and runs `code`, which [`runner_source`] read from `source`.
/// Returns the program's exit status and, with `capture`, what it printed.
pub fn runner(
    hooks: AnyApp,
    environment: &Environment,
    source: &str,
    code: &str,
    args: &[String],
    capture: bool,
) -> std::result::Result<(i32, String), CliError> {
    let failed = |e: Error| CliError::new("runner_failed", e.to_string());

    let binary = Binary::current()
        .ok_or_else(|| CliError::new("runner_failed", "cannot find the running program"))?;
    if !Path::new("Cargo.toml").exists() {
        return Err(
            CliError::not_found("manifest_not_found", "no Cargo.toml in this folder")
                .hint("run it from the app's root"),
        );
    }
    let example =
        Example::write(source, &program(code, hooks.type_name())).map_err(|e| failed(e.into()))?;
    let built = binary.build_example(&example.name).map_err(failed);
    drop(example);

    let mut program = Command::new(built?);
    program
        .args(args)
        .env(env_vars::LOCO_ENV, environment.to_string());
    if capture {
        program.stdout(Stdio::piped());
    }
    let ran = program
        .spawn()
        .and_then(Child::wait_with_output)
        .map_err(|e| failed(e.into()))?;
    // Killed by a signal: no code.
    Ok((
        ran.status.code().unwrap_or(1),
        String::from_utf8_lossy(&ran.stdout).into_owned(),
    ))
}

/// The code in `source`: a file, `-` for standard input, or the code itself.
pub fn runner_source(source: &str) -> std::result::Result<String, CliError> {
    let unreadable =
        |e: std::io::Error| CliError::new("unreadable_file", format!("cannot read {source}: {e}"));
    if source == "-" {
        let mut code = String::new();
        std::io::stdin()
            .read_to_string(&mut code)
            .map_err(unreadable)?;
        return Ok(code);
    }
    let path = Path::new(source);
    if path.is_dir() {
        return Err(
            CliError::usage("not_a_file", format!("`{source}` is a folder"))
                .hint("name a Rust file, `-` for standard input, or the code itself"),
        );
    }
    if path.is_file() {
        return fs::read_to_string(path).map_err(unreadable);
    }
    if path.extension().is_some_and(|e| e == "rs") {
        return Err(
            CliError::not_found("file_not_found", format!("no file named `{source}`")).hint(
                "check the path; it takes a Rust file, `-` for standard input, or the code itself",
            ),
        );
    }
    Ok(source.to_string())
}

/// The program around `code`. The first line of `code` stays on line 1, so the
/// compiler's line numbers are the file's. A file with its own `main` is a
/// whole program already.
fn program(code: &str, app: &str) -> String {
    if code.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("fn main(") || line.starts_with("async fn main(")
    }) {
        return code.to_string();
    }
    let end = if code.trim_end().ends_with("Ok(())") {
        ""
    } else {
        ";Ok(())"
    };
    format!(
        "#![allow(unused, clippy::all)] use loco_rs::prelude::*; \
         #[tokio::main] async fn main() -> loco_rs::Result<()> {{ \
         loco_rs::cli::run_script::<{app}>(script).await }} \
         async fn script(ctx: &loco_rs::app::AppContext, args: &[String]) -> loco_rs::Result<()> {{ \
         let db = &ctx.db; {code}\n{end}}}\n"
    )
}

/// The example's source file, removed when dropped.
struct Example {
    name: String,
    path: PathBuf,
    /// The `examples` folder, when this made it.
    made: Option<PathBuf>,
}

impl Example {
    fn write(source: &str, program: &str) -> std::io::Result<Self> {
        // One name per script, so running it again compiles incrementally and
        // two scripts do not overwrite each other.
        let mut hasher = DefaultHasher::new();
        source.hash(&mut hasher);
        let name = format!("loco_runner_{:016x}", hasher.finish());
        let dir = PathBuf::from("examples");
        let made = (!dir.exists()).then(|| dir.clone());
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{name}.rs"));
        fs::write(&path, program)?;
        Ok(Self { name, path, made })
    }
}

impl Drop for Example {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
        if let Some(dir) = &self.made {
            // Fails, as it should, when something else is in there by now.
            let _ = fs::remove_dir(dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_keeps_its_line_numbers() {
        let program = program("let a = 1;\nprintln!(\"{a}\") // done", "blog::app::App");
        let mut lines = program.lines();
        assert!(lines.next().unwrap().ends_with("let a = 1;"));
        assert_eq!(lines.next().unwrap(), "println!(\"{a}\") // done");
        assert_eq!(lines.next().unwrap(), ";Ok(())}");
        assert!(program.contains("run_script::<blog::app::App>"));
    }

    #[test]
    fn a_whole_program_and_a_final_ok_are_left_alone() {
        let whole = "use x::y;\nfn main() {}\n";
        assert_eq!(program(whole, "blog::app::App"), whole);
        assert!(program("run()?;\nOk(())\n", "a::App").ends_with("Ok(())\n\n}\n"));
    }

    #[test]
    fn a_missing_file_is_not_taken_for_code() {
        let e = runner_source("scripts/nope.rs").unwrap_err();
        assert_eq!(e.code, "file_not_found");
        assert_eq!(
            runner_source("println!(\"hi\")").unwrap(),
            "println!(\"hi\")"
        );
    }
}
