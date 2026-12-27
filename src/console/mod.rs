//! `cargo loco console`, `cargo loco eval` and `cargo loco runner`.
//!
//! The console is a [Rhai](loco_orm::console::rhai) prompt over the app's
//! models (`Hooks::models`): Rust-like syntax, no compile step. Each call
//! blocks on the ORM. `runner` is the way to full Rust: it compiles a file as
//! an example of the app and runs it with `ctx` and `db` in scope.

mod contain;
mod http;
mod reload;
mod repl;
mod runner;
mod session;

use loco_orm::console::{inspect_rows, json_rows, rhai::EvalAltResult, Printed};
use tokio::sync::oneshot;

pub use runner::{run_script, runner, runner_source};
pub use session::Mode;

use crate::{
    app::{object::AnyApp, AppContext},
    cli::{
        output::{CliError, ExitCode, OutputFormat},
        Audit, Reply,
    },
    environment::Environment,
    Error, Result,
};
use session::Prepared;

/// Runs `f` on a thread of its own: script functions block on the runtime, so
/// they must not run on one of its threads.
async fn on_console_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    let (tx, rx) = oneshot::channel();
    std::thread::Builder::new()
        .name("loco-console".to_string())
        // Rhai recurses on the native stack.
        .stack_size(16 * 1024 * 1024)
        .spawn(move || {
            let _ = tx.send(f());
        })?;
    rx.await
        .map_err(|_| Error::string("the console thread panicked"))
}

/// `cargo loco console`: the prompt, until `exit` or end of input.
///
/// Ends with exit code 3 when the session refused anything, so a piped script
/// does not look as if all of it ran. With `audit`, every line is recorded
/// before it runs.
pub async fn console(
    hooks: AnyApp,
    ctx: AppContext,
    mode: Mode,
    limit: Option<usize>,
    audit: Option<Audit>,
) -> std::result::Result<(), CliError> {
    if crate::cli::output::json_mode() && std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        return Err(CliError::needs_confirmation(
            "the console would prompt, and `--json` never does",
        )
        .hint("run `cargo loco eval '<expression>' --json`, or pipe the lines in"));
    }
    let limit = limit.map(all_when_0);
    let prepared = Prepared::new(ctx, mode).await?;
    let binary = reload::Binary::current();
    on_console_thread(move || repl::run(hooks, prepared, limit, binary.as_ref(), audit.as_ref()))
        .await?
}

/// What `eval` prints.
#[derive(serde::Serialize)]
struct Evaluated {
    value: serde_json::Value,
    /// Rows the value leaves out.
    more: u64,
    sql: Vec<String>,
    ms: f64,
}

/// `cargo loco eval '<expression>'`: evaluates once and prints the value.
pub async fn eval(
    hooks: AnyApp,
    ctx: AppContext,
    source: String,
    mode: Mode,
    limit: Option<usize>,
    format: OutputFormat,
) -> std::result::Result<Reply, CliError> {
    let limit = limit.map(all_when_0);
    let prepared = Prepared::new(ctx, mode).await?;
    // Script values stay on their thread; what is printed leaves it.
    let result = on_console_thread(move || {
        let mut session = prepared.session(hooks);
        let done = session.eval(&source, |engine, value| match format {
            OutputFormat::Json => json_rows(engine, value, limit),
            OutputFormat::Text => {
                inspect_rows(engine, value, limit).map(|Printed { value, more }| Printed {
                    value: value.into(),
                    more,
                })
            }
        });
        if let Some(notice) = &done.held_mail {
            crate::say::say_err!("{notice}");
        }
        let lost = session.protection_lost();
        session.close();
        if let Some(why) = lost {
            return Err(protection_lost(&why));
        }
        match done.value {
            // The value would hide that part of the expression did not run.
            _ if !done.refusals.is_empty() => Err(refused(done.refusals.join("; "), mode)),
            Ok(Printed { value, more }) => Ok(Evaluated {
                value,
                more,
                sql: done.sql.into_iter().map(|s| s.sql).collect(),
                ms: (done.elapsed.as_secs_f64() * 10_000.0).round() / 10.0,
            }),
            Err(e) => Err(eval_error(&e, mode)),
        }
    })
    .await?;
    let evaluated = result?;
    if evaluated.more > 0 {
        crate::say::say_err!("{}", more_rows(evaluated.more));
    }
    Ok(Reply {
        text: evaluated.value.as_str().unwrap_or_default().to_string(),
        json: serde_json::to_value(evaluated).map_err(Error::from)?,
    })
}

const fn all_when_0(limit: usize) -> usize {
    if limit == 0 {
        usize::MAX
    } else {
        limit
    }
}

/// What says that the value printed is not all of it.
fn more_rows(more: u64) -> String {
    let rows = if more == 1 { "row" } else { "rows" };
    format!("{more} more {rows}, use --limit <N> (0 for all)")
}

/// The error as the prompt prints it: what to change, when a method exists but
/// is not callable from a script.
fn message(e: &EvalAltResult) -> String {
    if let EvalAltResult::ErrorTerminated(why, _) = e.unwrap_inner() {
        return why.to_string();
    }
    loco_orm::console::explain(e).unwrap_or_else(|| e.to_string())
}

/// The next step for an error whose message does not name it.
fn hint(e: &EvalAltResult) -> Option<String> {
    match e {
        EvalAltResult::ErrorInFunctionCall(_, _, inner, _) => hint(inner),
        EvalAltResult::ErrorModuleNotFound(name, _) => Some(format!(
            "list the model in `Hooks::models` in src/app.rs: models.register::<{name}>()"
        )),
        _ => None,
    }
}

/// The session refused something: exit code 3, as every refusal.
fn refused(message: String, mode: Mode) -> CliError {
    CliError::new("read_only", message)
        .exit(ExitCode::NeedsConfirmation)
        .hint(if mode == Mode::Sandbox {
            "rerun without --sandbox; in production also with --write"
        } else {
            "rerun with --write to allow writes"
        })
}

/// The transaction that protects the database is gone or can write.
fn protection_lost(why: &str) -> CliError {
    CliError::new(
        "protection_lost",
        format!("stopped: the database no longer protects the session: {why}"),
    )
    .exit(ExitCode::NeedsConfirmation)
}

fn eval_error(e: &EvalAltResult, mode: Mode) -> CliError {
    let message = message(e);
    if let Some(hint) = hint(e) {
        return CliError::not_found("model_not_found", message).hint(hint);
    }
    if matches!(e, EvalAltResult::ErrorParsing(..)) {
        return CliError::usage("parse_error", message);
    }
    if mode == Mode::ReadOnly && session::is_write_refusal(&message) {
        return refused(message, mode);
    }
    CliError::new("eval_failed", message)
}

/// The mode the flags select: read-only in production unless told otherwise.
pub fn console_mode(
    environment: &Environment,
    sandbox: bool,
    read_only: bool,
    write: bool,
) -> Mode {
    match (sandbox, read_only, write) {
        (true, ..) => Mode::Sandbox,
        (_, true, _) => Mode::ReadOnly,
        (.., true) => Mode::ReadWrite,
        _ if *environment == Environment::Production => Mode::ReadOnly,
        _ => Mode::ReadWrite,
    }
}

#[cfg(test)]
mod tests;
