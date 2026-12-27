//! `cargo loco logs`: a log of JSON lines, filtered. The development server
//! writes `log/development.jsonl`; `--file` reads what another environment
//! printed with `logger.format: json`.

use std::{
    fmt::Write as _,
    io::{BufRead, BufReader, Read},
    path::Path,
};

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};

use super::output::{self, CliError, ExitCode, OutputFormat};
use crate::{environment::Environment, instrumentation::RequestRecord, logger};

/// The least severity to show.
#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    fn of(name: &str) -> Option<Self> {
        <Self as clap::ValueEnum>::from_str(name, true).ok()
    }
}

/// `90s`, `5m`, `2h` or `1d`.
///
/// # Errors
/// When `text` is not a number followed by one of those units.
pub fn parse_since(text: &str) -> Result<Duration, String> {
    let expected = || format!("`{text}` is not a duration such as 90s, 5m, 2h or 1d");
    let (number, unit) = text.split_at(text.len().saturating_sub(1));
    let number: u32 = number.parse().map_err(|_| expected())?;
    let seconds = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 60 * 60,
        "d" => 24 * 60 * 60,
        _ => return Err(expected()),
    };
    Ok(Duration::seconds(i64::from(number) * seconds))
}

/// The JSON object in `line`, which `docker logs --timestamps` and other tools
/// put something in front of.
fn entry(line: &str) -> Option<Value> {
    serde_json::from_str(&line[line.find('{')?..]).ok()
}

/// The entries no older than `since` and at least `level`.
fn select(entries: Vec<Value>, since: Option<DateTime<Utc>>, level: Option<Level>) -> Vec<Value> {
    entries
        .into_iter()
        .filter(|entry| {
            let recent = since.is_none_or(|since| {
                entry["timestamp"]
                    .as_str()
                    .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
                    .is_some_and(|at| at >= since)
            });
            let severe = level.is_none_or(|level| {
                entry["level"]
                    .as_str()
                    .and_then(Level::of)
                    .is_some_and(|found| found >= level)
            });
            recent && severe
        })
        .collect()
}

fn text(entry: &Value) -> String {
    let head = format!(
        "{} {}",
        entry["timestamp"].as_str().unwrap_or("-"),
        entry["level"].as_str().unwrap_or("-")
    );
    if entry["event"] == "request"
        && let Ok(record) = serde_json::from_value::<RequestRecord>(entry.clone())
    {
        return format!("{head}\n{}", record.block());
    }
    let mut line = format!("{head} {}", entry["target"].as_str().unwrap_or(""));
    if let Some(fields) = entry["fields"].as_object() {
        for (name, value) in fields {
            let value = value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_string);
            if name == "message" {
                let _ = write!(line, " {value}");
            } else {
                let _ = write!(line, " {name}={value}");
            }
        }
    }
    line
}

/// Print the log in `file` (`-` is standard input), or the one the server of
/// `environment` writes.
pub fn run(
    environment: &Environment,
    file: Option<&Path>,
    since: Option<Duration>,
    level: Option<Level>,
    format: OutputFormat,
) -> ExitCode {
    match read(environment, file) {
        Ok(entries) => {
            let entries = select(entries, since.map(|since| Utc::now() - since), level);
            let shown = entries.iter().map(text).collect::<Vec<_>>().join("\n");
            output::emit(format, &json!({ "logs": entries }), &shown)
        }
        Err(err) => output::emit_error(format, &err),
    }
}

fn read(environment: &Environment, file: Option<&Path>) -> Result<Vec<Value>, CliError> {
    let path = file.map_or_else(|| logger::dev_log_path(environment), Path::to_path_buf);
    let source: Box<dyn Read> = if path.as_os_str() == "-" {
        Box::new(std::io::stdin())
    } else {
        let file = std::fs::File::open(&path).map_err(|err| {
            let hint = if file.is_some() {
                "`--file` takes the path of a log, or `-` for standard input".to_string()
            } else if *environment == Environment::Development {
                "the development server (`cargo loco start`) writes it".to_string()
            } else {
                format!(
                    "only the development server writes a file; in {environment} the app logs to \
                     standard output. Read that where the app runs (`docker logs`, `kamal app \
                     logs`, `journalctl -o cat`) and pipe it in: `docker logs <container> 2>&1 | \
                     cargo loco logs --file -`"
                )
            };
            CliError::not_found(
                "log_not_found",
                format!("cannot read {}: {err}", path.display()),
            )
            .hint(&hint)
        })?;
        Box::new(file)
    };
    parse(BufReader::new(source).lines().map_while(Result::ok))
}

/// The entries of a log. One with text and no entry is an error: an empty
/// answer would say that nothing happened.
fn parse(lines: impl Iterator<Item = String>) -> Result<Vec<Value>, CliError> {
    let mut entries = Vec::new();
    let mut other = false;
    for line in lines {
        match entry(&line) {
            Some(entry) => entries.push(entry),
            None => other |= !line.trim().is_empty(),
        }
    }
    if entries.is_empty() && other {
        return Err(CliError::usage("log_not_json", "the log has no JSON lines")
            .hint("set `logger.format: json` in the config of the environment that wrote it"));
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_by_age_and_level() {
        assert_eq!(parse_since("5m").unwrap(), Duration::minutes(5));
        assert!(parse_since("5").is_err());
        assert!(parse_since("m").is_err());
        let line = |at: DateTime<Utc>, level: &str| {
            json!({ "timestamp": at.to_rfc3339(), "level": level }).to_string()
        };
        let now = Utc::now();
        let lines = vec![
            line(now - Duration::hours(1), "ERROR"),
            line(now, "INFO"),
            line(now, "ERROR"),
            "not json".to_string(),
        ];
        let found = select(
            parse(lines.into_iter()).unwrap(),
            Some(now - Duration::minutes(5)),
            Some(Level::Warn),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["level"], "ERROR");
    }

    #[test]
    fn reads_a_line_another_tool_put_something_in_front_of() {
        let lines = [
            "2026-01-01T00:00:00Z {\"level\":\"INFO\"}".to_string(),
            "listening on port 5150".to_string(),
        ];
        assert_eq!(
            parse(lines.into_iter()).unwrap(),
            [json!({ "level": "INFO" })]
        );
        assert!(parse(std::iter::empty()).unwrap().is_empty());
        let err = parse(["Started GET /".to_string()].into_iter()).unwrap_err();
        assert!(err.hint.unwrap().contains("logger.format: json"));
    }

    #[test]
    fn a_missing_log_says_where_the_environment_logs() {
        let hint = |environment, file: Option<&str>| {
            read(&environment, file.map(Path::new))
                .unwrap_err()
                .hint
                .unwrap()
        };
        assert!(hint(Environment::Production, None).contains("--file -"));
        assert!(hint(Environment::Test, None).contains("standard output"));
        assert!(hint(Environment::Production, Some("no/such.log")).contains("path of a log"));
    }
}
