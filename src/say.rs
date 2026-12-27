//! The lines the framework prints for a person: the boot banner, tables and
//! progress. Built without the `cli` feature too, since boot prints as well;
//! `crate::cli::output` has the public functions.

use std::{
    fmt,
    io::Write as _,
    sync::atomic::{AtomicBool, Ordering},
};

/// Every line [`say!`] printed, for the `output` field of a `--json` reply.
#[cfg(feature = "cli")]
static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// The lines `say!` has printed so far.
#[cfg(feature = "cli")]
#[must_use]
pub fn said() -> Vec<String> {
    SAID.lock().map(|s| s.clone()).unwrap_or_default()
}

static JSON_MODE: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "cli")]
pub fn set_json_mode(json: bool) {
    JSON_MODE.store(json, Ordering::Relaxed);
}

/// Whether the command runs under `--json`.
#[must_use]
pub fn json_mode() -> bool {
    JSON_MODE.load(Ordering::Relaxed)
}

/// Whether the lines are part of a log in JSON (`logger.format: json`).
static JSON_LOG: AtomicBool = AtomicBool::new(false);

/// From now on each line is a JSON object like the log's others: what reads
/// the log reads stdout, and has no use for a line that is not JSON. For a
/// server and for the commands a deployment runs before it, not for one that
/// answers a person.
pub fn write_json_log(logger: &crate::config::Logger) {
    if logger.enable && matches!(logger.format, crate::logger::Format::Json) {
        JSON_LOG.store(true, Ordering::Relaxed);
        colored::control::set_override(false);
    }
}

/// Whether [`write_json_log`] turned the lines into JSON.
#[must_use]
pub fn writes_json_log() -> bool {
    JSON_LOG.load(Ordering::Relaxed) && !json_mode()
}

/// `text` as lines of a log in JSON, in the logger's own layout.
fn log_lines(text: &str, fields: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let mut all = serde_json::Map::new();
        all.insert("message".to_string(), line.into());
        for (name, value) in fields {
            all.insert((*name).to_string(), (*value).into());
        }
        let line = serde_json::json!({
            "timestamp": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true),
            "level": "INFO",
            "fields": all,
            "target": "loco_rs::cli",
        });
        out.push_str(&line.to_string());
        out.push('\n');
    }
    out
}

/// A line of the JSON log with more fields than its message.
pub fn log_line(message: &str, fields: &[(&str, &str)]) {
    let lines = log_lines(message, fields);
    let _ = std::io::stdout().lock().write_all(lines.as_bytes());
}

/// Human-readable progress or tables a command prints while it works:
/// stdout normally, stderr under `--json`. Use it instead of `println!` in
/// anything a CLI command calls.
pub fn say_args(args: fmt::Arguments<'_>) {
    #[cfg(feature = "cli")]
    if let Ok(mut said) = SAID.lock()
        && said.len() < 10_000
    {
        said.push(args.to_string());
    }
    // A closed pipe (`| head`) is not a reason to fail, or to panic.
    if json_mode() {
        let _ = writeln!(std::io::stderr().lock(), "{args}");
    } else if writes_json_log() {
        log_line(&args.to_string(), &[]);
    } else {
        let _ = writeln!(std::io::stdout().lock(), "{args}");
    }
}

/// `eprintln!` for a line whose reader may have gone away (`2>&1 | head`).
macro_rules! say_err {
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stderr().lock(), $($arg)*);
    }};
}
pub(crate) use say_err;

/// `println!` for output that must not reach stdout under `--json`.
macro_rules! say {
    () => { $crate::say::say_args(format_args!("")) };
    ($($arg:tt)*) => { $crate::say::say_args(format_args!($($arg)*)) };
}
pub(crate) use say;

#[cfg(test)]
mod tests {
    #[test]
    fn a_line_of_the_json_log_is_one_object() {
        let lines = super::log_lines("\none \"quoted\"\n\ntwo\n", &[("modes", "server")]);
        let lines: Vec<serde_json::Value> = lines
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["fields"]["message"], "one \"quoted\"");
        assert_eq!(lines[1]["fields"]["message"], "two");
        assert_eq!(lines[1]["fields"]["modes"], "server");
        assert_eq!(lines[1]["level"], "INFO");
        assert!(lines[1]["timestamp"].is_string());
    }
}
