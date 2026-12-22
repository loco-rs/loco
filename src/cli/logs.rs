//! `cargo loco logs`: the development log (`log/<environment>.jsonl`), filtered.

use std::{
    fmt::Write as _,
    io::{BufRead, BufReader},
    path::Path,
};

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};

use super::output::{self, CliError, ExitCode, OutputFormat};
use crate::instrumentation::RequestRecord;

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

/// The entries of `lines` no older than `since` and at least `level`.
fn select(
    lines: impl Iterator<Item = String>,
    since: Option<DateTime<Utc>>,
    level: Option<Level>,
) -> Vec<Value> {
    lines
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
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

/// Print the log at `path`.
pub fn run(
    path: &Path,
    since: Option<Duration>,
    level: Option<Level>,
    format: OutputFormat,
) -> ExitCode {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(err) => {
            let err = CliError::not_found(
                "log_not_found",
                format!("cannot read {}: {err}", path.display()),
            )
            .hint("the development server (`cargo loco start`) writes it");
            return output::emit_error(format, &err);
        }
    };
    let entries = select(
        BufReader::new(file).lines().map_while(Result::ok),
        since.map(|since| Utc::now() - since),
        level,
    );
    let shown = entries.iter().map(text).collect::<Vec<_>>().join("\n");
    output::emit(format, &json!({ "logs": entries }), &shown)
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
            lines.into_iter(),
            Some(now - Duration::minutes(5)),
            Some(Level::Warn),
        );
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["level"], "ERROR");
    }
}
