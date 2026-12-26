use serde::{Deserialize, Serialize};

use crate::logger;

/// Logger configuration
///
/// The Loco logging stack is built on `tracing`, using a carefuly
/// crafted stack of filters and subscribers. We filter out noise,
/// apply a log level across your app, and sort out back traces for
/// a great developer experience.
///
/// Example (development):
/// ```yaml
/// # config/development.yaml
/// logger:
///   enable: true
///   pretty_backtrace: true
///   level: debug
///   format: compact
/// ```
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Logger {
    /// Enable log write to stdout
    pub enable: bool,

    /// Enable nice display of backtraces, in development this should be on.
    /// Turn it off in performance sensitive production deployments.
    #[serde(default)]
    pub pretty_backtrace: bool,

    /// Set the logger level.
    ///
    /// * options: `trace` | `debug` | `info` | `warn` | `error`
    /// * default: `info`
    #[serde(default)]
    pub level: logger::LogLevel,

    /// Set the logger format.
    ///
    /// * options: `compact` | `pretty` | `json` | `rails`
    ///
    /// `rails` prints one block per request (`Started .. Completed ..`) with
    /// its SQL; `json` writes the same as one object per line.
    /// * default: `compact`
    #[serde(default)]
    pub format: logger::Format,

    /// Override our custom tracing filter.
    ///
    /// Set this to your own filter if you want to see traces from internal
    /// libraries. See more [here](https://docs.rs/tracing-subscriber/latest/tracing_subscriber/filter/struct.EnvFilter.html#directives)
    #[serde(default)]
    pub override_filter: Option<String>,

    /// Enable the `process_action.controller`, `sql.orm` and
    /// `deliver.mailer` spans (`perform.job` is always on), for an exporter such as OpenTelemetry added with
    /// `Hooks::log_layers`. Off, they cost nothing and `compact` lines carry
    /// no span fields; `format: rails` always has them on.
    #[serde(default)]
    pub spans: bool,

    /// The parts of a name that keep its value out of the log, Rails'
    /// `config.filter_parameters`: `passw` filters `password=..` in a URL, a
    /// `password` field, and `"password": ".."` in JSON.
    ///
    /// A list set here is the whole list. Default:
    /// [`DEFAULT_PARAMETERS`](crate::logger::filter::DEFAULT_PARAMETERS).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_parameters: Option<Vec<String>>,

    /// Set this if you want to write log to file
    #[serde(default)]
    pub file_appender: Option<LoggerFileAppender>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct LoggerFileAppender {
    /// Enable logger file appender
    pub enable: bool,

    /// Enable write log to file non-blocking
    #[serde(default)]
    pub non_blocking: bool,

    /// Set the logger file appender level.
    ///
    /// * options: `trace` | `debug` | `info` | `warn` | `error`
    pub level: logger::LogLevel,

    /// Set the logger file appender format.
    ///
    /// * options: `compact` | `pretty` | `json` | `rails`
    pub format: logger::Format,

    /// Set the logger file appender rotation.
    pub rotation: logger::Rotation,

    /// Set the logger file appender dir
    ///
    /// default is `./logs`
    pub dir: Option<String>,

    /// Set log filename prefix
    pub filename_prefix: Option<String>,

    /// Set log filename suffix
    pub filename_suffix: Option<String>,

    /// Set the logger file appender keep max log files.
    pub max_log_files: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_and_format_default_when_left_out() {
        let logger: Logger = serde_yaml::from_str("enable: true\n").expect("parse");
        assert!(logger.enable);
        assert!(matches!(logger.level, logger::LogLevel::Info));
        assert!(matches!(logger.format, logger::Format::Compact));
        assert!(logger.override_filter.is_none());
        assert!(logger.file_appender.is_none());
    }
}
