//! How every `cargo loco` command reports its result, so a script or an
//! agent can drive the CLI without parsing prose.
//!
//! - `--json` on any command prints one JSON object on stdout and nothing
//!   else: `{"ok":true, ...}` on success, `{"ok":false,"error":{..}}` on
//!   failure.
//! - Every failure has one shape, [`CliError`]: a stable `code`, a `message`
//!   and an optional `hint` naming the next step.
//! - The process exit status is an [`ExitCode`]; scripts can branch on it
//!   without reading output.
//! - A command never prompts when stdout is not a terminal or `--yes` is
//!   given ([`is_interactive`]); one that needs a confirmation it cannot get
//!   fails with [`ExitCode::NeedsConfirmation`].

use std::{
    fmt,
    io::{IsTerminal, Write as _},
    sync::OnceLock,
};

use clap::Args;
use serde::Serialize;

/// The process exit status of a `cargo loco` command.
///
/// | code | meaning |
/// |---|---|
/// | 0 | success |
/// | 1 | the command ran and failed |
/// | 2 | bad usage: an unknown command or flag, or an argument that cannot be used |
/// | 3 | needs confirmation: rerun with `--yes`, or with `--write` for a write that was refused |
/// | 4 | not found: the named task, generator, record or file does not exist |
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExitCode {
    /// 0: success.
    Ok,
    /// 1: the command ran and failed.
    Error,
    /// 2: bad usage.
    Usage,
    /// 3: the command would prompt, but cannot; rerun with `--yes`. Also a
    /// refused write to production, or one of a read-only `eval` or `console`.
    NeedsConfirmation,
    /// 4: what the command names does not exist.
    NotFound,
}

impl ExitCode {
    /// The numeric status.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Ok => 0,
            Self::Error => 1,
            Self::Usage => 2,
            Self::NeedsConfirmation => 3,
            Self::NotFound => 4,
        }
    }
}

impl From<ExitCode> for std::process::ExitCode {
    fn from(code: ExitCode) -> Self {
        Self::from(code.code())
    }
}

/// The output flags every command takes.
#[derive(Debug, Clone, Copy, Default, Args)]
pub struct OutputArgs {
    /// Print one JSON object on stdout instead of text.
    #[arg(long, global = true)]
    pub json: bool,
    /// Answer yes to every confirmation instead of prompting.
    #[arg(long, short = 'y', global = true)]
    pub yes: bool,
}

impl OutputArgs {
    /// The format these flags select.
    #[must_use]
    pub const fn format(&self) -> OutputFormat {
        if self.json {
            OutputFormat::Json
        } else {
            OutputFormat::Text
        }
    }
}

/// What a command prints on stdout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OutputFormat {
    /// Text for a person.
    #[default]
    Text,
    /// One JSON object.
    Json,
}

/// The one shape every CLI failure takes.
///
/// In JSON it prints as
/// `{"ok":false,"error":{"code":"task_not_found","message":"..","hint":".."}}`;
/// `code` is stable snake case that scripts can match on, `message` is for a
/// person, `hint` names the next step. The command line adds a hint to an error that has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CliError {
    /// Stable identifier, snake case, e.g. `task_not_found`.
    pub code: String,
    /// What went wrong.
    pub message: String,
    /// The next step, e.g. "run `cargo loco task` to list tasks".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The exit status this failure ends the process with.
    #[serde(skip)]
    pub exit: ExitCode,
}

impl CliError {
    /// A failure with exit status [`ExitCode::Error`].
    #[must_use]
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            hint: None,
            exit: ExitCode::Error,
        }
    }

    /// Bad usage, exit status 2.
    #[must_use]
    pub fn usage(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, message).exit(ExitCode::Usage)
    }

    /// A missing task, generator, record or file, exit status 4.
    #[must_use]
    pub fn not_found(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, message).exit(ExitCode::NotFound)
    }

    /// A confirmation that cannot be asked, exit status 3, hinting `--yes`.
    #[must_use]
    pub fn needs_confirmation(message: impl Into<String>) -> Self {
        Self::new("needs_confirmation", message)
            .exit(ExitCode::NeedsConfirmation)
            .hint("rerun with --yes")
    }

    /// Sets the hint.
    #[must_use]
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Sets the exit status.
    #[must_use]
    pub const fn exit(mut self, exit: ExitCode) -> Self {
        self.exit = exit;
        self
    }

    /// The JSON object printed for this failure.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "ok": false, "error": self })
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "error: {}", self.message)?;
        if let Some(hint) = &self.hint {
            write!(f, "\nhint: {hint}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CliError {}

/// The JSON object printed for a success: `{"ok":true}` plus the fields of
/// `value`, e.g. `{"ok":true,"value":3}` or `{"ok":true,"migrated":2}`.
///
/// A `value` that does not serialize to an object is put under `"value"`.
#[must_use]
pub fn success_json<T: Serialize + ?Sized>(value: &T) -> serde_json::Value {
    let value = serde_json::to_value(value).unwrap_or(serde_json::Value::Null);
    let mut out = serde_json::Map::new();
    out.insert("ok".to_string(), serde_json::Value::Bool(true));
    match value {
        serde_json::Value::Object(fields) => {
            for (k, v) in fields {
                if k != "ok" {
                    out.insert(k, v);
                }
            }
        }
        serde_json::Value::Null => {}
        other => {
            out.insert("value".to_string(), other);
        }
    }
    serde_json::Value::Object(out)
}

/// Prints a success in `format`: the JSON object from [`success_json`], or
/// `text` for a person. Returns [`ExitCode::Ok`].
pub fn emit<T: Serialize + ?Sized>(format: OutputFormat, value: &T, text: &str) -> ExitCode {
    match format {
        OutputFormat::Json => print_line(&success_json(value).to_string()),
        OutputFormat::Text => {
            if !text.is_empty() {
                print_line(text);
            }
        }
    }
    ExitCode::Ok
}

/// Prints a failure in `format`: the JSON object on stdout, or the message
/// and hint on stderr. Returns the failure's exit status.
pub fn emit_error(format: OutputFormat, err: &CliError) -> ExitCode {
    match format {
        OutputFormat::Json => print_line(&err.to_json().to_string()),
        OutputFormat::Text => {
            let _ = writeln!(std::io::stderr().lock(), "{err}");
        }
    }
    err.exit
}

/// The process's own stdout, once [`claim_stdout`] has pointed the
/// descriptor everything else prints on at stderr.
static OWN_STDOUT: OnceLock<std::fs::File> = OnceLock::new();

/// Under `--json`: stdout is for the one object. What anything else prints
/// there (a task's `println!`, a program the command starts) goes to stderr.
///
/// On Windows only the framework's own lines are kept off stdout.
pub(super) fn claim_stdout() {
    #[cfg(unix)]
    {
        let _ = std::io::stdout().flush();
        // The copy is closed on exec, so a child cannot write to it either.
        let Ok(own) = rustix::io::fcntl_dupfd_cloexec(std::io::stdout(), 3) else {
            return;
        };
        if rustix::stdio::dup2_stdout(std::io::stderr()).is_ok() {
            let _ = OWN_STDOUT.set(own.into());
        }
    }
}

/// Undoes `claim_stdout`, for a program that takes this one's place.
#[cfg(all(unix, feature = "console"))]
pub fn release_stdout() {
    if let Some(own) = OWN_STDOUT.get() {
        let _ = rustix::stdio::dup2_stdout(own);
    }
}

/// Prints a command's result on stdout. A reader that has gone away
/// (`| head`) is not an error.
pub fn print_line(line: &str) {
    let _ = OWN_STDOUT.get().map_or_else(
        || writeln!(std::io::stdout().lock(), "{line}"),
        |mut own| writeln!(own, "{line}"),
    );
}

/// What a shell reports for a program that `SIGPIPE` ended.
const CLOSED_PIPE: i32 = 141;

/// From now on a `println!` whose reader has gone away (`cargo loco task x |
/// head -1`) ends the process without a word, as it does for other Unix
/// programs, instead of panicking. The status is 141, since the command did
/// not finish. Not for a server, which goes on without its reader.
pub(crate) fn end_on_closed_pipe() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if info.payload_as_str().is_some_and(is_closed_pipe) {
            std::process::exit(CLOSED_PIPE);
        }
        previous(info);
    }));
}

/// Whether a panic is the one of `println!` and `eprintln!` on a pipe that
/// nobody reads: `EPIPE`, and `ERROR_BROKEN_PIPE` and `ERROR_NO_DATA` on
/// Windows.
fn is_closed_pipe(panic: &str) -> bool {
    panic.starts_with("failed printing to std")
        && ["(os error 32)", "(os error 109)", "(os error 232)"]
            .iter()
            .any(|code| panic.ends_with(code))
}

/// The lines `say!` has printed so far.
#[must_use]
pub fn said() -> Vec<String> {
    crate::say::said()
}

/// Whether the command runs under `--json`.
#[must_use]
pub fn json_mode() -> bool {
    crate::say::json_mode()
}

/// Human-readable progress or tables a command prints while it works:
/// stdout normally, stderr under `--json`. Use it instead of `println!` in
/// anything a CLI command calls.
pub fn say_args(args: fmt::Arguments<'_>) {
    crate::say::say_args(args);
}

/// Called once by the CLI entry point: under `--json`, `say!` writes to
/// stderr so stdout holds the one JSON object and nothing else.
pub fn set_json_mode(json: bool) {
    crate::say::set_json_mode(json);
    #[cfg(debug_assertions)]
    loco_gen::set_stdout_to_stderr(json);
}

/// Whether a command may prompt: only when neither `--yes` nor `--json` was
/// given and both stdin and stdout are terminals.
#[must_use]
pub fn is_interactive(yes: bool) -> bool {
    let stdout = OWN_STDOUT
        .get()
        .map_or_else(|| std::io::stdout().is_terminal(), IsTerminal::is_terminal);
    !yes && !json_mode() && std::io::stdin().is_terminal() && stdout
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_closed_pipe_ends_the_process_quietly() {
        for closed in [
            "failed printing to stdout: Broken pipe (os error 32)",
            "failed printing to stderr: The pipe is being closed. (os error 232)",
        ] {
            assert!(is_closed_pipe(closed), "{closed}");
        }
        for other in [
            "failed printing to stdout: No space left on device (os error 28)",
            "cannot send the report: Broken pipe (os error 32)",
        ] {
            assert!(!is_closed_pipe(other), "{other}");
        }
    }

    #[test]
    fn exit_codes_are_stable() {
        assert_eq!(ExitCode::Ok.code(), 0);
        assert_eq!(ExitCode::Error.code(), 1);
        assert_eq!(ExitCode::Usage.code(), 2);
        assert_eq!(ExitCode::NeedsConfirmation.code(), 3);
        assert_eq!(ExitCode::NotFound.code(), 4);
    }

    #[test]
    fn an_error_has_one_shape() {
        let err = CliError::not_found("task_not_found", "no task named `publish`")
            .hint("run `cargo loco task` to list tasks");
        assert_eq!(err.exit, ExitCode::NotFound);
        assert_eq!(
            err.to_json(),
            serde_json::json!({
                "ok": false,
                "error": {
                    "code": "task_not_found",
                    "message": "no task named `publish`",
                    "hint": "run `cargo loco task` to list tasks",
                }
            })
        );
        let bare = CliError::new("failed", "boom").to_json();
        assert!(bare["error"].get("hint").is_none());
    }

    #[test]
    fn a_success_carries_ok_and_its_fields() {
        assert_eq!(
            success_json(&3),
            serde_json::json!({ "ok": true, "value": 3 })
        );
        assert_eq!(
            success_json(&serde_json::json!({ "migrated": 2 })),
            serde_json::json!({ "ok": true, "migrated": 2 })
        );
        assert_eq!(success_json(&()), serde_json::json!({ "ok": true }));
    }

    #[test]
    fn yes_is_never_interactive() {
        assert!(!is_interactive(true));
    }

    #[test]
    fn needs_confirmation_hints_yes() {
        let err = CliError::needs_confirmation("drop the database?");
        assert_eq!(err.exit, ExitCode::NeedsConfirmation);
        assert_eq!(err.hint.as_deref(), Some("rerun with --yes"));
    }
}
