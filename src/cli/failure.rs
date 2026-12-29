//! What a failed command reports: a code of its own and the next step, for
//! every command and every error.

use std::path::Path;

use clap::error::{ContextKind, ContextValue, ErrorKind};

use super::output::{CliError, ExitCode};
use crate::{
    environment::Environment,
    errors::{Coded, PROTECTED},
    Error,
};

/// The code of an error that says nothing about itself. [`complete`] replaces it.
pub(super) const UNNAMED: &str = "error";

/// An error whose message is all there is to it.
pub(super) fn unnamed(message: impl Into<String>) -> CliError {
    CliError::new(UNNAMED, message)
}

/// `err` with a code and a hint, when it lacks one. `command` is the one that
/// failed: `["db", "migrate"]`.
pub(super) fn complete(mut err: CliError, command: &[String]) -> CliError {
    let name = command.join(" ");
    if err.code == UNNAMED {
        err.code = if name.is_empty() {
            "failed".to_string()
        } else {
            format!("{}_failed", name.replace([' ', '-'], "_"))
        };
    }
    if err.hint.is_none() {
        err.hint = Some(next_step(&err, &name));
    }
    err
}

fn next_step(err: &CliError, command: &str) -> String {
    let family = command.split(' ').next().unwrap_or_default();
    let step = match err.code.as_str() {
        "parse_error" => "correct the expression; it is Rhai, close to Rust: `Post::find(1).title`",
        "eval_failed" => "`cargo loco describe` lists the models, their columns and associations",
        "protection_lost" => "start again; nothing after this ran",
        "runner_failed" => "the compiler's messages are above; run it from the app's root",
        "already_exists" => {
            "nothing was generated; `cargo loco destroy` undoes an earlier `cargo loco generate`"
        }
        "app_not_ready" => "nothing was generated; make that change and run the command again",
        "app_update_failed" => "nothing else was changed; correct it and run the command again",
        "credentials_error" => {
            "check the key: `LOCO_MASTER_KEY`, or the `.key` file beside the credentials"
        }
        "invalid_credentials" => "nothing was saved; the credentials are one YAML document",
        "credentials_abandoned" => "run `cargo loco credentials edit` again",
        "no_editor" | "editor_failed" => {
            "set `EDITOR` to a program that waits until the file is closed, or use `--from-file`"
        }
        "io_error" | "not_written" | "unreadable_file" => {
            "check that the path exists and that you may read and write it"
        }
        "permission_denied" => "check who owns the file, or run as a user who may use it",
        "config_error" | "invalid_config" => {
            "correct config/<env>.yaml; `cargo loco config show` prints it when it loads"
        }
        _ if err.exit == ExitCode::Usage => return help_for(command),
        _ => match family {
            "db" => {
                "`cargo loco db status` shows the migrations, `cargo loco doctor` checks the \
                 database"
            }
            "jobs" => "`cargo loco doctor` checks the queue",
            "task" => "the task reported it; `cargo loco task` lists the tasks and what they take",
            "start" | "scheduler" | "console" => {
                "`cargo loco doctor` checks the database, the queue and the config"
            }
            "generate" | "destroy" => {
                "`git status` shows what was written; `cargo loco generate override` lists the \
                 templates"
            }
            "doctor" => "correct it and run `cargo loco doctor` again",
            _ => "`cargo loco doctor` checks the app",
        },
    };
    step.to_string()
}

/// Where a command's arguments are described.
fn help_for(command: &str) -> String {
    if command.is_empty() {
        "run `cargo loco help` to list the commands".to_string()
    } else {
        format!("run `cargo loco help {command}` for its arguments")
    }
}

/// The strings clap keeps under `kind`.
fn context(err: &clap::Error, kind: ContextKind) -> Vec<String> {
    match err.get(kind) {
        Some(ContextValue::String(one)) => vec![one.clone()],
        Some(ContextValue::Strings(all)) => all.clone(),
        _ => Vec::new(),
    }
}

/// A command line that clap refused, as one object: what clap prints on more
/// than one line is in the message and the hint.
pub(super) fn usage(err: &clap::Error, command: &[String]) -> CliError {
    let text = err.to_string();
    let mut message = text
        .lines()
        .next()
        .unwrap_or("usage error")
        .trim_start_matches("error: ")
        .to_string();
    match err.kind() {
        ErrorKind::MissingRequiredArgument => {
            message = format!(
                "missing: {}",
                context(err, ContextKind::InvalidArg).join(", ")
            );
        }
        ErrorKind::InvalidValue => {
            let valid = context(err, ContextKind::ValidValue);
            if !valid.is_empty() {
                message = format!("{message}, only one of: {}", valid.join(", "));
            }
        }
        ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            message = format!("`cargo loco {}` needs a subcommand", command.join(" "));
            let valid = context(err, ContextKind::ValidSubcommand);
            if !valid.is_empty() {
                message = format!("{message}, one of: {}", valid.join(", "));
            }
        }
        _ => {}
    }
    let near: Vec<String> = [ContextKind::SuggestedSubcommand, ContextKind::SuggestedArg]
        .into_iter()
        .flat_map(|kind| context(err, kind))
        // An alias of one letter is near everything.
        .filter(|name| name.len() > 1)
        .map(|name| format!("`{name}`"))
        .collect();
    let help = help_for(&command.join(" "));
    let hint = if near.is_empty() {
        help
    } else {
        format!("did you mean {}? Or {help}", near.join(" or "))
    };
    CliError::usage("usage", message).hint(hint)
}

/// The errors that name their own code: those of the framework, and a
/// [`CliError`] that a task returned.
pub(super) fn named(err: Box<dyn std::error::Error + Send + Sync>) -> CliError {
    let err = match err.downcast::<CliError>() {
        Ok(own) => return *own,
        Err(err) => err,
    };
    match err.downcast::<Coded>() {
        Ok(coded) => {
            let exit = if coded.code == PROTECTED {
                ExitCode::NeedsConfirmation
            } else {
                ExitCode::Error
            };
            CliError::new(coded.code, coded.message)
                .exit(exit)
                .hint(coded.hint)
        }
        Err(err) => unnamed(err.to_string()),
    }
}

/// No configuration for the environment: it is misspelled, or this is another
/// folder.
pub(super) fn no_config(environment: &str, folder: &Path) -> CliError {
    let mut there: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let environment = name.strip_suffix(".yaml")?;
            // Not `test.local`, nor another file of the folder.
            let named = |c: char| c.is_ascii_lowercase() || c == '_';
            (environment.chars().all(named) && environment != "scheduler")
                .then(|| environment.to_string())
        })
        .collect();
    there.sort();
    let err = CliError::not_found(
        "config_not_found",
        format!(
            "there is no `{}`",
            folder.join(format!("{environment}.yaml")).display()
        ),
    );
    err.hint(if there.is_empty() {
        "run it from the app's root, or name the folder in `LOCO_CONFIG_FOLDER`".to_string()
    } else {
        format!("the environments here are {}", there.join(", "))
    })
}

/// An error of the system: a file, an address, a program.
pub(super) fn io(err: &std::io::Error) -> CliError {
    use std::io::ErrorKind as Io;

    let message = err.to_string();
    if message.starts_with(crate::app::CANNOT_LISTEN) {
        return if err.kind() == Io::AddrInUse {
            CliError::new("address_in_use", message).hint(
                "stop the other process, or pass `--port <PORT>` (`server.port` in \
                 config/<env>.yaml)",
            )
        } else {
            CliError::new("address_unavailable", message).hint(
                "pass an address of this machine with `--binding` (`server.binding` in \
                 config/<env>.yaml), such as `localhost` or `0.0.0.0`, and a port from 1024 up \
                 with `--port`",
            )
        };
    }
    match err.kind() {
        Io::NotFound => {
            CliError::not_found("not_found", message).hint("check the path, or the name you gave")
        }
        Io::IsADirectory => {
            CliError::usage("not_a_file", message).hint("name a file, not a folder")
        }
        Io::PermissionDenied => CliError::new("permission_denied", message),
        _ => CliError::new("io_error", message),
    }
}

/// An error of the scheduler or of its file.
pub(super) fn scheduler(err: crate::scheduler::Error) -> CliError {
    use std::io::ErrorKind as Io;

    use crate::scheduler::Error as Scheduler;

    match err {
        Scheduler::Empty => CliError::new("not_configured", "schedulers not configured")
            .hint("add a `scheduler:` block to config/<env>.yaml"),
        Scheduler::TaskNotFound(name) => CliError::not_found(
            "task_not_found",
            format!("the schedule runs the task `{name}`, which the app does not have"),
        )
        .hint("run `cargo loco task` to list the tasks, or set `shell: true` for a shell command"),
        Scheduler::ConfigNotFound { path, error } if error.kind() != Io::NotFound => {
            io(&std::io::Error::new(
                error.kind(),
                format!("cannot read `{}`: {error}", path.display()),
            ))
        }
        Scheduler::ConfigNotFound { path, error } => CliError::not_found(
            "not_found",
            format!("cannot read `{}`: {error}", path.display()),
        )
        .hint("check the path given to `--config`"),
        err @ Scheduler::InvalidConfigSchema { .. } => {
            CliError::usage("invalid_schedule", err.to_string())
                .hint("`cargo loco generate scheduler` writes a file to start from")
        }
        err @ Scheduler::InvalidCronSyntax { .. } => {
            CliError::new("invalid_schedule", err.to_string())
                .hint("write it as `every 5 minutes`, or in the fields of cron: `0 */5 * * * *`")
        }
        Scheduler::IO(err) => io(&err),
    }
}

/// An error of a generator. A name or a field that cannot be used is bad usage.
#[cfg(debug_assertions)]
pub(super) fn generator(err: loco_gen::Error) -> CliError {
    match err {
        loco_gen::Error::InvalidName(message) => CliError::usage("invalid_name", message),
        loco_gen::Error::InvalidField(message) => CliError::usage("invalid_field", message),
        loco_gen::Error::Exists(message) => CliError::new("already_exists", message),
        loco_gen::Error::AppNotReady(message) => CliError::new("app_not_ready", message),
        err @ loco_gen::Error::TemplateNotFound { .. } => {
            CliError::not_found("template_not_found", err.to_string())
                .hint("run `cargo loco generate override` to list them")
        }
        loco_gen::Error::IO(err) => io(&err),
        err => unnamed(err.to_string()),
    }
}

/// The file of a SQLite database that cannot be used. PostgreSQL's failures name the server and the
/// setting; SQLite says `unable to open database file`.
#[cfg(loco_db)]
pub(super) fn database_file(path: &str, message: &str) -> CliError {
    CliError::new(
        "database_file_unusable",
        format!("cannot use the SQLite database `{path}`: {message}"),
    )
    .hint(
        "correct `database.uri` in config/<env>.yaml, or let this user write to the file and to its \
         folder, where SQLite keeps `-wal` and `-shm` files beside it",
    )
}

/// The errors a config does not load with.
pub(super) fn config(err: Error, environment: &Environment) -> CliError {
    let err = CliError::from(err);
    if err.code != UNNAMED {
        return err;
    }
    // Only the credentials are read with a key, and their errors say where it came from.
    let hint = if err.message.contains("(key from ") {
        "check the key: `LOCO_MASTER_KEY`, or the `.key` file beside the credentials".to_string()
    } else {
        format!("correct config/{environment}.yaml, or the variables it reads")
    };
    CliError::new("invalid_config", err.message).hint(hint)
}
