//! In production a command that changes something needs `--write` and an actor
//! (`LOCO_ACTOR`), and is recorded in the audit file before it runs. So does one that reaches a
//! database of production, whatever the environment it runs in is called.
//!
//! The record is a line of JSON in `log/audit.jsonl`, in the app's folder. A
//! file needs neither the config nor the database, so it also covers
//! `credentials edit`, which must work when the config does not load, and
//! `db drop`, which leaves no database to keep a record in.

use std::{
    borrow::Cow,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use super::output::{CliError, ExitCode};
use crate::{
    env_vars,
    environment::Environment,
    logger::filter::{self, ParameterFilter},
};

/// Where the records go, unless `LOCO_AUDIT_LOG` names another file.
const AUDIT_FILE: &str = "log/audit.jsonl";

/// What a command does. `Commands::effect` names one for every command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Effect {
    /// Changes nothing.
    Reads,
    /// Only writes files into a working copy (source code, a dump). It leaves
    /// the running app's data alone, so it needs no `--write`.
    WritesFiles,
    /// Runs the app itself until it is stopped. Starting an app is not a
    /// maintenance command, so it needs no `--write`.
    RunsApp,
    /// Changes the app's data, queue or credentials: needs `--write` in
    /// production. Holds the command's name for messages.
    Changes(String),
}

/// Why a command counts as one in production.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Target {
    /// The environment is `production`.
    Environment,
    /// The command reaches a database of production, in an environment of another name.
    #[cfg(loco_db)]
    Database(crate::db::Belongs, Environment),
}

impl Target {
    pub(super) fn of(environment: &Environment) -> Option<Self> {
        (*environment == Environment::Production).then_some(Self::Environment)
    }

    /// `production`, or which database it is and how that is known.
    pub(super) fn describe(&self) -> String {
        match self {
            Self::Environment => "production".to_string(),
            #[cfg(loco_db)]
            Self::Database(crate::db::Belongs::Marked(name), environment) => format!(
                "production: the database `{name}` is marked `production` in \
                 `ar_internal_metadata`, though this runs in `{environment}`"
            ),
            #[cfg(loco_db)]
            Self::Database(crate::db::Belongs::Unmarked(name), environment) => format!(
                "production: LOCO_ENV says so, and the database `{name}` does not say which \
                 environment it belongs to, though this runs in `{environment}`"
            ),
        }
    }

    pub(super) fn hint(&self, then: &str) -> String {
        match self {
            Self::Environment => then.to_string(),
            #[cfg(loco_db)]
            Self::Database(..) => format!(
                "check `database.uri` and `queue.uri`; if this is the database you mean, {then}. \
                 For a copy that is not in production any more, run `cargo loco db migrate` once \
                 with {}=1: it marks the copy as one of this environment",
                env_vars::DISABLE_ENVIRONMENT_CHECK
            ),
        }
    }
}

/// A production write that was allowed. It must be recorded before it runs.
#[derive(Debug, Clone)]
#[must_use = "record the command before it runs"]
pub struct Audit {
    actor: String,
    command: Vec<String>,
}

/// One line of the audit file.
#[derive(serde::Serialize)]
struct Record<'a> {
    time: String,
    actor: &'a str,
    environment: &'a str,
    command: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    /// What starting the app is about to do to the database.
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    changes: &'a [String],
}

impl Audit {
    /// Append the command to the audit file, with the `code` it is about to
    /// run when it runs any. Filtered parameters are left out of both.
    ///
    /// # Errors
    /// `audit_failed`, exit status 3, when the record cannot be written. The
    /// command must not run then.
    pub fn record(&self, code: Option<&str>) -> Result<(), CliError> {
        self.record_in(&Self::file(), &filter::current(), code, &[])
    }

    /// The audit file: `LOCO_AUDIT_LOG`, else `log/audit.jsonl`.
    fn file() -> PathBuf {
        env_vars::var(env_vars::AUDIT_LOG)
            .filter(|path| !path.trim().is_empty())
            .map_or_else(|| PathBuf::from(AUDIT_FILE), PathBuf::from)
    }

    /// Record a shell job that the scheduler is about to run. A task it runs
    /// is a command of its own, with its own record.
    ///
    /// # Errors
    /// `audit_failed`, as in [`Self::record`]. The job must not run then.
    pub(crate) fn record_shell_job(name: &str, run: &str, actor: String) -> Result<(), CliError> {
        let audit = Self {
            actor,
            command: ["scheduler", "--name", name].map(String::from).to_vec(),
        };
        audit.record(Some(run))?;
        audit.log();
        Ok(())
    }

    fn record_in(
        &self,
        path: &Path,
        filter: &ParameterFilter,
        code: Option<&str>,
        changes: &[String],
    ) -> Result<(), CliError> {
        let command = command_line(&self.command, filter);
        let record = Record {
            time: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            actor: &self.actor,
            environment: "production",
            command: &command,
            code: code.map(|code| without_values(code, filter)),
            changes,
        };
        serde_json::to_string(&record)
            .map_err(io::Error::from)
            .and_then(|line| append(path, &one_line(&line)))
            .map_err(|e| {
                CliError::new(
                    "audit_failed",
                    format!("cannot record the command in {}: {e}", path.display()),
                )
                .exit(ExitCode::NeedsConfirmation)
                .hint("make that file writable, or name another one in LOCO_AUDIT_LOG")
            })
    }

    /// Say on stderr and in the log that the command runs.
    pub(super) fn announce(&self) {
        let command = command_line(&self.command, &filter::current());
        crate::say::say_err!(
            "audit: actor={:?} command={command:?} environment=production",
            self.actor
        );
    }

    /// The same for the app's log, once there is one.
    pub(super) fn log(&self) {
        let command = command_line(&self.command, &filter::current());
        tracing::info!(
            target: "loco_rs::audit",
            actor = ?self.actor,
            command = ?command,
            "production write"
        );
    }
}

/// Who starts an app, when `LOCO_ACTOR` does not say.
#[cfg(loco_db)]
const START: &str = "start";

/// Records the `changes` that starting the app is about to make to a production
/// database, as `auto_migrate` asks for. The config is the permission, so
/// nothing is refused: a record that cannot be written is an error in the log,
/// and the app starts.
#[cfg(loco_db)]
pub fn record_start(environment: &Environment, changes: &[String]) {
    if *environment != Environment::Production || changes.is_empty() {
        return;
    }
    let audit = Audit {
        actor: env_vars::var(env_vars::ACTOR)
            .filter(|actor| !actor.trim().is_empty())
            .unwrap_or_else(|| START.to_string()),
        command: super::typed(),
    };
    if let Err(e) = audit.record_in(&Audit::file(), &filter::current(), None, changes) {
        tracing::error!(hint = e.hint.as_deref(), "{}", e.message);
    }
    audit.announce();
    audit.log();
}

/// What a filtered value shows as.
const FILTERED: &str = "[FILTERED]";

/// Appends `line` and waits until it is on the disk.
fn append(path: &Path, line: &str) -> io::Result<()> {
    // Before opening: a pipe would block, and a device keeps nothing.
    if fs::metadata(path).is_ok_and(|found| !found.is_file()) {
        return Err(io::Error::other("not a regular file"));
    }
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder)?;
    }
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(format!("{line}\n").as_bytes())?;
    file.sync_data()
}

/// JSON escapes the control characters; these end a line in some programs too.
fn one_line(json: &str) -> String {
    json.replace('\u{85}', "\\u0085")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// `code` without the values of filtered names. The filter knows the ways a log
/// line writes a value; code also has `password = 'x'` and `password.eq("x")`.
fn without_values(code: &str, filter: &ParameterFilter) -> String {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(start) = rest.find(word) {
        let name_end = rest[start..]
            .find(|c| !word(c))
            .map_or(rest.len(), |n| start + n);
        let value = filter
            .matches(&rest[start..name_end])
            .then(|| literal_after(&rest[name_end..]))
            .flatten();
        let Some((from, to)) = value else {
            out.push_str(&rest[..name_end]);
            rest = &rest[name_end..];
            continue;
        };
        out.push_str(&rest[..name_end + from]);
        out.push_str(FILTERED);
        rest = &rest[name_end + to..];
    }
    out.push_str(rest);
    filter.line(&out).into_owned()
}

/// Where the string or number is that `text`, which follows a name, compares
/// or sets the name to.
fn literal_after(text: &str) -> Option<(usize, usize)> {
    let quoted = |text: &str| {
        let slashes = text.len() - text.trim_start_matches('\\').len();
        let quote = text[slashes..].chars().next()?;
        matches!(quote, '"' | '\'' | '`').then_some((slashes, quote))
    };
    // The end of `"name"`, `'name'` or `\"name\"`.
    let mut at = quoted(text).map_or(0, |(slashes, _)| slashes + 1);
    let between = |c: char| c.is_whitespace() || "=<>!:,(".contains(c);
    // `.eq(`, ` LIKE `
    let mut words = 0;
    loop {
        at += text[at..].len() - text[at..].trim_start_matches(between).len();
        let after = &text[at..];
        if let Some((slashes, quote)) = quoted(after) {
            return Some((at, at + string_len(after, slashes, quote)));
        }
        if let Some(tag) = dollar_tag(after) {
            let len = after[tag.len()..]
                .find(tag)
                .map_or(after.len(), |n| n + 2 * tag.len());
            return Some((at, at + len));
        }
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            let len = after
                .find(|c: char| !(c.is_alphanumeric() || c == '.' || c == '_'))
                .unwrap_or(after.len());
            return Some((at, at + len));
        }
        let word = after.strip_prefix('.').unwrap_or(after);
        let len = word
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(word.len());
        words += 1;
        let operator = after.starts_with('.') && word[len..].starts_with('(')
            || ["like", "ilike", "in", "not"]
                .iter()
                .any(|known| word[..len].eq_ignore_ascii_case(known));
        // `E'..'` and its like.
        let prefix = len == 1 && quoted(&word[1..]).is_some();
        if len == 0 || words > 3 || !(operator || prefix) {
            return None;
        }
        at += after.len() - word.len() + len;
    }
}

/// The length of the string that `text` opens with `quote` after `slashes`
/// backslashes; all of `text` when it does not end.
fn string_len(text: &str, slashes: usize, quote: char) -> usize {
    let mut seen = 0;
    let mut chars = text.char_indices().skip(slashes + 1).peekable();
    while let Some((at, c)) = chars.next() {
        if c == quote && (seen == slashes || (slashes == 0 && seen % 2 == 0)) {
            // SQL doubles a quote to keep it in the string.
            if slashes == 0 && chars.next_if(|(_, next)| *next == quote).is_some() {
                continue;
            }
            return at + 1;
        }
        seen = if c == '\\' { seen + 1 } else { 0 };
    }
    text.len()
}

/// The `$tag$` that `text` starts with.
fn dollar_tag(text: &str) -> Option<&str> {
    let inner = text.strip_prefix('$')?;
    let end = inner.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
    (inner[end..].starts_with('$') && !inner.starts_with(|c: char| c.is_ascii_digit()))
        .then(|| &text[..end + 2])
}

/// `args` as one line that a shell reads back as the same words, without the
/// values of filtered names: `name=value`, `name:value`, `--name value`.
fn command_line(args: &[String], filter: &ParameterFilter) -> String {
    let mut value_is_next = false;
    let words: Vec<String> = args
        .iter()
        .map(|arg| {
            if std::mem::take(&mut value_is_next) && !arg.starts_with('-') {
                return FILTERED.to_string();
            }
            let name_end = arg
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')))
                .unwrap_or(arg.len());
            let (name, rest) = arg.split_at(name_end);
            if !filter.matches(name) {
                return without_values(arg, filter);
            }
            match rest.chars().next() {
                None => {
                    value_is_next = name.starts_with('-');
                    arg.clone()
                }
                // `Token::find(1)` is code, not a value.
                Some(':') if rest.starts_with("::") => without_values(arg, filter),
                Some(sign @ (':' | '=')) => format!("{name}{sign}{FILTERED}"),
                Some(_) => without_values(arg, filter),
            }
        })
        .collect();
    words
        .iter()
        .map(|word| {
            // Only NUL cannot be quoted, and an argument cannot hold one.
            shlex::try_quote(word).unwrap_or(Cow::Borrowed(word))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Allow `command`, which changes something.
///
/// Outside production always, in production only with `--write` and with
/// `LOCO_ACTOR` naming who runs it. The caller records the returned [`Audit`] before it runs the command.
///
/// # Errors
/// Exit status 3 in production: `write_required` without `--write`,
/// `actor_required` when `LOCO_ACTOR` is unset or empty.
pub fn require_write(
    command: &str,
    write: bool,
    environment: &Environment,
) -> Result<Option<Audit>, CliError> {
    let args = shlex::split(command).unwrap_or_else(|| vec![command.to_string()]);
    check(
        command,
        args,
        write,
        environment,
        env_vars::var(env_vars::ACTOR),
    )
}

/// [`require_write`] for the command `name` that was typed as `args`.
fn check(
    name: &str,
    args: Vec<String>,
    write: bool,
    environment: &Environment,
    actor: Option<String>,
) -> Result<Option<Audit>, CliError> {
    Target::of(environment)
        .map(|target| check_on(&target, name, args, write, actor))
        .transpose()
}

/// Allow the command `name`, typed as `args`, which changes something in `target`.
pub(super) fn check_on(
    target: &Target,
    name: &str,
    args: Vec<String>,
    write: bool,
    actor: Option<String>,
) -> Result<Audit, CliError> {
    let production = target.describe();
    let refuse = |code: &'static str, message: String, then: &str| {
        Err(CliError::new(code, message)
            .exit(ExitCode::NeedsConfirmation)
            .hint(target.hint(then)))
    };
    if !write {
        return refuse(
            "write_required",
            format!("`{name}` writes to {production}"),
            "rerun with --write",
        );
    }
    match actor {
        Some(actor) if !actor.trim().is_empty() => Ok(Audit {
            actor,
            command: args,
        }),
        _ => refuse(
            "actor_required",
            format!("`{name}` writes to {production}. LOCO_ACTOR does not say who runs it"),
            "set LOCO_ACTOR to your name, or to the name of the program that runs the command",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRODUCTION: Environment = Environment::Production;

    fn words(args: &[&str]) -> Vec<String> {
        args.iter().map(ToString::to_string).collect()
    }

    fn check_migrate(
        write: bool,
        environment: &Environment,
        actor: Option<&str>,
    ) -> Result<Option<Audit>, CliError> {
        check(
            "db migrate",
            words(&["db", "migrate", "--write"]),
            write,
            environment,
            actor.map(ToString::to_string),
        )
    }

    fn audit(actor: &str, command: &[&str]) -> Audit {
        Audit {
            actor: actor.to_string(),
            command: words(command),
        }
    }

    #[test]
    fn only_production_asks_for_write() {
        assert!(
            require_write("db migrate", false, &Environment::Development)
                .unwrap()
                .is_none()
        );
        let err = require_write("db migrate", false, &PRODUCTION).unwrap_err();
        assert_eq!(err.code, "write_required");
        assert_eq!(err.exit, ExitCode::NeedsConfirmation);
        let audit = check_migrate(true, &PRODUCTION, Some("ada")).unwrap();
        assert!(audit.is_some());
    }

    #[test]
    fn production_asks_who_runs_the_command() {
        for actor in [None, Some(""), Some("  "), Some("\n")] {
            let err = check_migrate(true, &PRODUCTION, actor).unwrap_err();
            assert_eq!(err.code, "actor_required", "{actor:?}");
            assert_eq!(err.exit, ExitCode::NeedsConfirmation);
        }
        assert!(check_migrate(true, &Environment::Test, None)
            .unwrap()
            .is_none());
    }

    #[test]
    fn a_record_is_one_line_of_json() {
        let dir = tree_fs::TreeBuilder::default().create().unwrap();
        let path = dir.root.join("made/audit.jsonl");
        let filter = ParameterFilter::default();
        let forged = "ada\n{\"actor\":\"eve\"}\r\u{85}\u{2028}\u{2029}\u{1b}[2K";
        audit(forged, &["eval", "a\nb", "--write"])
            .record_in(&path, &filter, Some("a\nb"), &[])
            .unwrap();
        audit("bob", &["db", "drop"])
            .record_in(&path, &filter, None, &[])
            .unwrap();

        let text = fs::read_to_string(&path).unwrap();
        assert_eq!(text.matches('\n').count(), 2, "{text}");
        assert!(!text.contains(['\r', '\u{85}', '\u{2028}', '\u{2029}', '\u{1b}']));
        let lines: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines[0]["actor"], forged);
        assert_eq!(lines[0]["code"], "a\nb");
        assert_eq!(lines[1]["actor"], "bob");
        assert_eq!(lines[1]["command"], "db drop");
        assert!(lines[1].get("code").is_none());
        let time = lines[1]["time"].as_str().unwrap();
        assert!(chrono::DateTime::parse_from_rfc3339(time).is_ok(), "{time}");
    }

    #[test]
    fn a_record_that_cannot_be_kept_refuses_the_command() {
        let dir = tree_fs::TreeBuilder::default().create().unwrap();
        let file = dir.root.join("file");
        fs::write(&file, "").unwrap();
        let audit = audit("ada", &["db", "drop"]);
        for path in [dir.root.clone(), file.join("audit.jsonl")] {
            let err = audit
                .record_in(&path, &ParameterFilter::default(), None, &[])
                .unwrap_err();
            assert_eq!(err.code, "audit_failed");
            assert_eq!(err.exit, ExitCode::NeedsConfirmation);
        }
        #[cfg(unix)]
        assert!(audit
            .record_in(
                Path::new("/dev/null"),
                &ParameterFilter::default(),
                None,
                &[]
            )
            .is_err());
    }

    #[test]
    fn a_record_leaves_filtered_values_out() {
        let filter = ParameterFilter::default();
        for args in [
            &["task", "reset", "password:hunter2"][..],
            &["task", "reset", "password=hunter2"],
            &["task", "reset", "--password", "hunter2"],
            &["task", "reset", "--password=hunter2"],
            &["eval", "User::first().set(#{password: \"hunter2\"})"],
        ] {
            let line = command_line(&words(args), &filter);
            assert!(!line.contains("hunter2"), "{line}");
            assert!(line.contains("password"), "{line}");
        }
        assert_eq!(
            command_line(&words(&["eval", "Token::find(1)", "id:7"]), &filter),
            "eval 'Token::find(1)' id:7"
        );

        for code in [
            "UPDATE users SET password = 'hunter2' WHERE id = 7",
            "UPDATE users SET password='it''s hunter2' WHERE id = 7",
            "UPDATE users SET \"password\" = E'hunter2' WHERE id = 7",
            "UPDATE users SET password = $x$hunter2$x$ WHERE id = 7",
            r#"sql("SET \"password\" = 'hunter2' WHERE id = 7")"#,
            "SELECT 1 WHERE password LIKE 'hunter2' AND id = 7",
            r#"User::password.eq("a \" hunter2"), id = 7"#,
            r#"user.set(User::password, "hunter2"), id = 7"#,
        ] {
            let shown = without_values(code, &filter);
            assert!(!shown.contains("hunter2"), "{shown}");
            assert!(shown.contains("id = 7"), "{shown}");
        }
        for code in [
            "let token = Token::find(1)",
            "token.name == \"x\"",
            "id = 'x'",
        ] {
            assert_eq!(without_values(code, &filter), code);
        }

        let dir = tree_fs::TreeBuilder::default().create().unwrap();
        let path = dir.root.join("audit.jsonl");
        audit("ada", &["console"])
            .record_in(
                &path,
                &filter,
                Some("sql(\"UPDATE users SET password = 'hunter2' WHERE id = 7\")"),
                &[],
            )
            .unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("hunter2"), "{text}");
        assert!(text.contains("WHERE id = 7"), "{text}");
    }
}
