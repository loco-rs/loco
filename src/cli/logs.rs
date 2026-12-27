//! `cargo loco logs`: a log of JSON lines, filtered. The development server
//! writes `log/development.jsonl`; `--file` reads what another environment
//! printed with `logger.format: json`.

use std::{
    collections::VecDeque,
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

/// How many entries `--json` prints when `--limit` is not given: an object of a
/// whole log is more than its reader can take.
const JSON_LIMIT: usize = 100;

/// Which entries to show.
#[derive(Debug, Default)]
pub struct Filter {
    pub since: Option<Duration>,
    pub level: Option<Level>,
    /// The newest so many; `0` is all of them.
    pub limit: Option<usize>,
}

impl Filter {
    /// Whether `entry` is no older than `since` and severe enough.
    fn takes(&self, entry: &Value, since: Option<DateTime<Utc>>) -> bool {
        let recent = since.is_none_or(|since| {
            entry["timestamp"]
                .as_str()
                .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
                .is_some_and(|at| at >= since)
        });
        let severe = self.level.is_none_or(|level| {
            entry["level"]
                .as_str()
                .and_then(Level::of)
                .is_some_and(|found| found >= level)
        });
        recent && severe
    }

    /// How many entries to print in `format`, or all.
    fn most(&self, format: OutputFormat) -> Option<usize> {
        let limit = match format {
            OutputFormat::Json => self.limit.or(Some(JSON_LIMIT)),
            OutputFormat::Text => self.limit,
        };
        limit.filter(|limit| *limit > 0)
    }
}

/// The newest entries, and how many before them were left out.
#[derive(Debug, Default, PartialEq)]
struct Found {
    entries: VecDeque<Value>,
    more: usize,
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
    filter: &Filter,
    format: OutputFormat,
) -> ExitCode {
    match read(environment, file, filter, filter.most(format)) {
        Ok(Found { entries, more }) => {
            if more > 0 && format == OutputFormat::Text {
                crate::say::say_err!("{more} older entries left out; `--limit 0` shows all");
            }
            let shown = entries.iter().map(text).collect::<Vec<_>>().join("\n");
            output::emit(format, &json!({ "logs": entries, "more": more }), &shown)
        }
        Err(err) => output::emit_error(format, &err),
    }
}

fn read(
    environment: &Environment,
    file: Option<&Path>,
    filter: &Filter,
    most: Option<usize>,
) -> Result<Found, CliError> {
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
    let mut failed = None;
    let lines = BufReader::new(source).split(b'\n').map_while(|line| {
        line.map(|line| String::from_utf8_lossy(&line).into_owned())
            .map_err(|err| failed = Some(err))
            .ok()
    });
    let found = parse(lines, filter, most);
    failed.map_or(found, |err| {
        Err(CliError::usage(
            "log_unreadable",
            format!("cannot read {}: {err}", path.display()),
        )
        .hint("`--file` takes the path of a log, or `-` for standard input"))
    })
}

/// The entries of a log. One with text and no entry is an error: an empty
/// answer would say that nothing happened.
fn parse(
    lines: impl Iterator<Item = String>,
    filter: &Filter,
    most: Option<usize>,
) -> Result<Found, CliError> {
    let since = filter.since.map(|since| Utc::now() - since);
    let mut found = Found::default();
    let (mut any, mut other) = (false, false);
    for line in lines {
        let Some(entry) = entry(&line) else {
            other |= !line.trim().is_empty();
            continue;
        };
        any = true;
        if !filter.takes(&entry, since) {
            continue;
        }
        found.entries.push_back(entry);
        if most.is_some_and(|most| found.entries.len() > most) {
            found.entries.pop_front();
            found.more += 1;
        }
    }
    if !any && other {
        return Err(CliError::usage("log_not_json", "the log has no JSON lines")
            .hint("set `logger.format: json` in the config of the environment that wrote it"));
    }
    Ok(found)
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
        let filter = Filter {
            since: Some(Duration::minutes(5)),
            level: Some(Level::Warn),
            limit: None,
        };
        let found = parse(lines.into_iter(), &filter, None).unwrap();
        assert_eq!(found.entries.len(), 1);
        assert_eq!(found.entries[0]["level"], "ERROR");
    }

    #[test]
    fn keeps_the_newest_and_says_how_many_it_left_out() {
        let lines = || {
            (0..250).map(|n| {
                let level = if n % 2 == 0 { "INFO" } else { "ERROR" };
                json!({ "level": level, "n": n }).to_string()
            })
        };
        let shown = |filter: &Filter, format| {
            let found = parse(lines(), filter, filter.most(format)).unwrap();
            let first = found.entries[0]["n"].as_u64().unwrap();
            (first, found.entries.len(), found.more)
        };
        let limit = |limit| Filter {
            limit,
            ..Filter::default()
        };
        assert_eq!(shown(&limit(None), OutputFormat::Json), (150, 100, 150));
        assert_eq!(shown(&limit(None), OutputFormat::Text), (0, 250, 0));
        assert_eq!(shown(&limit(Some(0)), OutputFormat::Json), (0, 250, 0));
        assert_eq!(shown(&limit(Some(7)), OutputFormat::Text), (243, 7, 243));
        // Only entries that the filter takes count.
        let severe = Filter {
            level: Some(Level::Error),
            ..Filter::default()
        };
        assert_eq!(shown(&severe, OutputFormat::Json), (51, 100, 25));
    }

    #[test]
    fn a_log_that_cannot_be_read_is_no_empty_log() {
        let read = |path: &Path| read(&Environment::Test, Some(path), &Filter::default(), None);
        let dir = tree_fs::TreeBuilder::default().create().unwrap();
        let err = read(&dir.root).unwrap_err();
        assert_eq!(
            (err.code.as_str(), err.exit),
            ("log_unreadable", ExitCode::Usage)
        );
        // One line that is no UTF-8 does not end it.
        let file = dir.root.join("log.jsonl");
        std::fs::write(
            &file,
            b"{\"level\":\"INFO\"}\n\xff\xfe\n{\"level\":\"WARN\"}\n",
        )
        .unwrap();
        assert_eq!(read(&file).unwrap().entries.len(), 2);
    }

    #[test]
    fn reads_a_line_another_tool_put_something_in_front_of() {
        let parse = |lines: std::vec::IntoIter<String>| parse(lines, &Filter::default(), None);
        let lines = vec![
            "2026-01-01T00:00:00Z {\"level\":\"INFO\"}".to_string(),
            "listening on port 5150".to_string(),
        ];
        assert_eq!(
            parse(lines.into_iter()).unwrap().entries,
            [json!({ "level": "INFO" })]
        );
        assert!(parse(vec![].into_iter()).unwrap().entries.is_empty());
        let err = parse(vec!["Started GET /".to_string()].into_iter()).unwrap_err();
        assert!(err.hint.unwrap().contains("logger.format: json"));
    }

    #[test]
    fn a_missing_log_says_where_the_environment_logs() {
        let hint = |environment, file: Option<&str>| {
            read(&environment, file.map(Path::new), &Filter::default(), None)
                .unwrap_err()
                .hint
                .unwrap()
        };
        assert!(hint(Environment::Production, None).contains("--file -"));
        assert!(hint(Environment::Test, None).contains("standard output"));
        assert!(hint(Environment::Production, Some("no/such.log")).contains("path of a log"));
    }
}
