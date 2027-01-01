//! The prompt of `cargo loco console`.

use std::{
    io::{BufRead, IsTerminal, Write},
    path::Path,
};

use colored::Colorize;
use loco_orm::console::{inspect_rows, rhai::EvalAltResult};
use rustyline::{error::ReadlineError, history::FileHistory, Config, Editor};

use super::{
    reload::Binary,
    session::{Prepared, Session},
    Mode,
};
use crate::{
    app::object::AnyApp,
    cli::{output::CliError, Audit},
    environment::Environment,
    say::say,
    Error, Result,
};

/// Where the lines typed so far are kept, in the app's folder.
const HISTORY: &str = "tmp/console_history";
const MAX_HISTORY: usize = 1000;

const HELP: &str = "\
Post::find(1)                a record
Post::published().count()    a query
let post = Post::first();    keep a value; `last` is the last one
sql(\"SELECT 1 AS one\")       rows as maps, or the count of a write
app.get(\"/api/posts/7\")      a request to the app: .status .headers .body .json()
app.post(\"/api/posts\", #{title: \"Hello\"})
reload()                     rebuild the app and start again, keeping the history
exit                         leave";

/// Runs the prompt until `exit` or end of input.
pub(super) fn run(
    hooks: AnyApp,
    prepared: Prepared,
    limit: Option<usize>,
    binary: Option<&Binary>,
    audit: Option<&Audit>,
    refused: bool,
) -> std::result::Result<(), CliError> {
    let mode = prepared.mode();
    let prompt = prompt(prepared.environment(), mode);
    say!("{}", banner(prepared.environment(), mode));
    let mut session = prepared.session(hooks);
    if std::io::stdin().is_terminal() {
        session.stop_line_on_ctrl_c()?;
    }
    let mut input = Input::open()?;
    let end = read_lines(
        &mut session,
        &mut input,
        &prompt,
        limit,
        binary,
        &mut |line| audit.map_or(Ok(()), |audit| audit.record(Some(line))),
        &mut std::io::stdout(),
    );
    let refused = refused
        || session.refused()
        || crate::env_vars::var(crate::env_vars::CONSOLE_REFUSED).is_some();
    session.close();
    match (end?, binary) {
        (End::Restart, Some(binary)) => Err(binary.restart(refused).into()),
        (End::NotRecorded(refusal), _) => Err(refusal),
        (End::ProtectionLost(why), _) => Err(super::protection_lost(&why)),
        _ if refused => Err(super::refused(
            "the session refused a write; see above".to_string(),
            mode,
        )),
        _ => Ok(()),
    }
}

/// `loco(dev, sandbox)> `.
fn prompt(environment: &Environment, mode: Mode) -> String {
    let environment = match environment {
        Environment::Development => "dev".to_string(),
        Environment::Production => "prod".to_string(),
        other => other.to_string(),
    };
    match mode {
        Mode::ReadWrite => format!("loco({environment})> "),
        Mode::Sandbox => format!("loco({environment}, sandbox)> "),
        Mode::ReadOnly => format!("loco({environment}, read-only)> "),
    }
}

fn banner(environment: &Environment, mode: Mode) -> String {
    let (how, note) = match mode {
        Mode::ReadWrite => ("", ""),
        Mode::Sandbox => (
            " in sandbox",
            "\nAny modifications you make will be rolled back on exit",
        ),
        Mode::ReadOnly => (
            " read-only",
            "\nThe session refuses writes; start with --write to allow them",
        ),
    };
    format!(
        "Loading {environment} environment{how} (Loco {}){note}\nType `help` for examples",
        env!("CARGO_PKG_VERSION")
    )
}

/// How the prompt ended.
#[derive(Debug)]
pub(super) enum End {
    Exit,
    /// The app was rebuilt: start the new binary.
    Restart,
    /// The database stopped protecting the session.
    ProtectionLost(String),
    /// A line that writes to production could not be recorded; it did not run.
    NotRecorded(CliError),
}

/// Reads and evaluates until the end, `record`ing each line first. Errors of a
/// line are printed, not returned.
pub(super) fn read_lines(
    session: &mut Session,
    input: &mut Input,
    prompt: &str,
    limit: Option<usize>,
    binary: Option<&Binary>,
    record: &mut dyn FnMut(&str) -> std::result::Result<(), CliError>,
    out: &mut impl Write,
) -> Result<End> {
    while let Some(source) = read_source(session, input, prompt)? {
        match source.trim() {
            "" => continue,
            "exit" | "quit" => return Ok(End::Exit),
            "help" => {
                writeln!(out, "{HELP}")?;
                continue;
            }
            _ => {}
        }
        // `reload` without parentheses, as `reload!` is typed in Rails.
        let source = if source.trim() == "reload" {
            "reload()"
        } else {
            &source
        };
        if let Err(refusal) = record(source) {
            return Ok(End::NotRecorded(refusal));
        }
        let done = session.eval(source, |engine, value| {
            if value.is_unit() {
                return Ok(None);
            }
            inspect_rows(engine, value, limit).map(Some)
        });
        for sent in &done.sql {
            writeln!(out, "  {}", sent.line.dimmed())?;
        }
        // An error already says what was refused.
        if done.value.is_ok() {
            for refusal in &done.refusals {
                writeln!(out, "{}", format!("refused: {refusal}").red())?;
            }
        }
        if let Some(notice) = &done.held_mail {
            writeln!(out, "{}", notice.dimmed())?;
        }
        match done.value {
            Ok(Some(shown)) => {
                writeln!(out, "=> {}", shown.value)?;
                if shown.more > 0 {
                    writeln!(out, "{}", super::more_rows(shown.more).dimmed())?;
                }
            }
            Ok(None) => {}
            Err(e) if matches!(*e, EvalAltResult::Exit(..)) => return Ok(End::Exit),
            Err(e) => {
                writeln!(out, "{}", format!("error: {}", super::message(&e)).red())?;
                if let Some(hint) = super::hint(&e) {
                    writeln!(out, "hint: {hint}")?;
                }
            }
        }
        if let Some(why) = session.protection_lost() {
            return Ok(End::ProtectionLost(why));
        }
        if session.take_reload() {
            match binary.map(Binary::rebuild) {
                Some(Ok(())) => return Ok(End::Restart),
                Some(Err(e)) => writeln!(out, "{e}; the console still runs the old code")?,
                None => writeln!(out, "cannot find the running program to rebuild it")?,
            }
        }
    }
    Ok(End::Exit)
}

/// One complete piece of source, over as many lines as it needs. An empty line
/// ends one that is still incomplete. `None` at the end of input.
fn read_source(session: &Session, input: &mut Input, prompt: &str) -> Result<Option<String>> {
    let continued = format!("{:>width$}", "* ", width = prompt.chars().count());
    let mut source = String::new();
    loop {
        let line = match input.read(if source.is_empty() {
            prompt
        } else {
            &continued
        })? {
            Read::Line(line) => line,
            Read::Interrupted => {
                source.clear();
                continue;
            }
            Read::End if source.is_empty() => return Ok(None),
            Read::End => break,
        };
        let stop = !source.is_empty() && line.trim().is_empty();
        if !source.is_empty() {
            source.push('\n');
        }
        source.push_str(&line);
        if stop || !session.is_incomplete(&source) {
            break;
        }
    }
    input.remember(&source);
    Ok(Some(source))
}

enum Read {
    Line(String),
    /// Ctrl-C: drop what was typed.
    Interrupted,
    End,
}

/// Where lines come from: a terminal with editing and history, or a pipe.
pub(super) enum Input {
    Terminal(Box<Editor<(), FileHistory>>),
    Pipe(Box<dyn BufRead>),
}

impl Input {
    fn open() -> Result<Self> {
        if !std::io::stdin().is_terminal() {
            return Ok(Self::Pipe(Box::new(std::io::stdin().lock())));
        }
        let config = Config::builder()
            .max_history_size(MAX_HISTORY)
            .map_err(Error::msg)?
            .build();
        let mut editor = Editor::with_config(config).map_err(Error::msg)?;
        let file = Path::new(HISTORY);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        if file.exists()
            && let Err(e) = editor.load_history(file)
        {
            crate::say::say_err!("cannot read {HISTORY}: {e}");
        }
        Ok(Self::Terminal(Box::new(editor)))
    }

    fn read(&mut self, prompt: &str) -> Result<Read> {
        match self {
            Self::Terminal(editor) => match editor.readline(prompt) {
                Ok(line) => Ok(Read::Line(line)),
                Err(ReadlineError::Interrupted) => Ok(Read::Interrupted),
                Err(ReadlineError::Eof) => Ok(Read::End),
                Err(e) => Err(Error::msg(e)),
            },
            Self::Pipe(lines) => {
                let mut line = String::new();
                if lines.read_line(&mut line)? == 0 {
                    return Ok(Read::End);
                }
                Ok(Read::Line(line.trim_end_matches(['\n', '\r']).to_string()))
            }
        }
    }

    /// Adds `source` to the history file at once, so a killed console and a
    /// `reload()` keep it.
    fn remember(&mut self, source: &str) {
        let Self::Terminal(editor) = self else { return };
        if source.trim().is_empty() {
            return;
        }
        let saved = editor
            .add_history_entry(source)
            .and_then(|_| editor.save_history(HISTORY));
        if let Err(e) = saved {
            tracing::debug!(err = %e, "console history not saved");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_names_the_environment_and_mode() {
        let dev = Environment::Development;
        assert_eq!(prompt(&dev, Mode::Sandbox), "loco(dev, sandbox)> ");
        assert_eq!(prompt(&dev, Mode::ReadWrite), "loco(dev)> ");
        assert_eq!(
            prompt(&Environment::Production, Mode::ReadOnly),
            "loco(prod, read-only)> "
        );
        assert_eq!(
            prompt(&Environment::Any("staging".into()), Mode::ReadWrite),
            "loco(staging)> "
        );
    }
}
