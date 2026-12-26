//! The Rails spelling of a command: `db:migrate` for `db migrate`.
//!
//! Only the command itself is read this way. What follows it is left alone, so
//! a task keeps its name in `cargo loco task posts:publish`.

use std::ffi::OsString;

use clap::{ArgAction, Command};

/// Rails commands whose words are not ours.
#[cfg(loco_db)]
const RAILS: [(&str, &[&str]); 9] = [
    (
        "db:abort_if_pending_migrations",
        &["db", "abort-if-pending-migrations"],
    ),
    // Followed by `VERSION=x`.
    ("db:migrate:up", &["db", "migrate", "--up"]),
    ("db:migrate:down", &["db", "migrate", "--down"]),
    ("db:migrate:reset", &["db", "reset", "--no-seed"]),
    ("db:truncate_all", &["db", "truncate"]),
    ("db:migrate:status", &["db", "status"]),
    ("db:migrate:redo", &["db", "redo"]),
    ("db:seed:replant", &["db", "seed", "--reset"]),
    ("db:setup", &["db", "prepare"]),
];
#[cfg(not(loco_db))]
const RAILS: [(&str, &[&str]); 0] = [];

/// `args` with a Rails-style command split into the words `root` knows.
pub fn split_command(root: &Command, args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut args: Vec<OsString> = args.into_iter().collect();
    let Some(at) = command_position(root, &args) else {
        return args;
    };
    let Some(typed) = args[at].to_str() else {
        return args;
    };
    let words: Vec<String> = if let Some((_, words)) = RAILS.iter().find(|(name, _)| *name == typed)
    {
        words.iter().map(ToString::to_string).collect()
    } else {
        let mut words = typed.split(':');
        let group = words.next().unwrap_or_default();
        // `posts:publish` alone is no command of ours: leave the error to clap.
        if !typed.contains(':')
            || !root
                .find_subcommand(group)
                .is_some_and(Command::has_subcommands)
        {
            return args;
        }
        std::iter::once(group)
            .chain(words)
            .map(str::to_string)
            .collect()
    };
    // `db:rollback STEP=2`, `db:migrate VERSION=1`, `db:migrate:up VERSION=1`
    let (variable, option) = match words.last().map(String::as_str) {
        Some("rollback" | "redo" | "forward") => ("STEP=", ""),
        Some("migrate") => ("VERSION=", "--to="),
        Some("--up" | "--down") => ("VERSION=", ""),
        _ => ("", ""),
    };
    if !variable.is_empty() {
        for arg in &mut args[at + 1..] {
            if let Some(value) = arg.to_str().and_then(|arg| arg.strip_prefix(variable)) {
                *arg = format!("{option}{value}").into();
            }
        }
    }
    args.splice(at..=at, words.into_iter().map(OsString::from));
    args
}

/// Where the command is: the first argument that is neither an option nor the
/// value of one.
fn command_position(root: &Command, args: &[OsString]) -> Option<usize> {
    let mut at = 1;
    while at < args.len() {
        let arg = args[at].to_str()?;
        if arg == "--" {
            return None;
        }
        let takes_next = if let Some(long) = arg.strip_prefix("--") {
            root.get_arguments()
                .any(|option| option.get_long() == Some(long) && takes_value(option))
        } else if let Some(shorts) = arg.strip_prefix('-') {
            let option = shorts.char_indices().find(|(_, short)| {
                root.get_arguments()
                    .any(|option| option.get_short() == Some(*short) && takes_value(option))
            });
            // `-e test`, but not `-etest`.
            option.is_some_and(|(i, short)| i + short.len_utf8() == shorts.len())
        } else {
            return Some(at);
        };
        at += if takes_next { 2 } else { 1 };
    }
    None
}

fn takes_value(option: &clap::Arg) -> bool {
    matches!(option.get_action(), ArgAction::Set | ArgAction::Append)
}
