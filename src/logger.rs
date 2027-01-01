//! initialization application logger.

mod fields;
pub mod filter;
pub(crate) mod late;
mod lines;

use std::{
    fs::File,
    io::{IsTerminal as _, Stdout, Write as _},
    sync::{Arc, Once, OnceLock},
};

use serde::{Deserialize, Serialize};
use serde_variant::to_variant_name;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::{
    fmt, fmt::MakeWriter, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Layer, Registry,
};

#[cfg(feature = "cli")]
use crate::{app::AppContext, environment::Environment};
use crate::{
    app::{
        object::{hooks_of, AnyApp},
        Hooks,
    },
    config,
    instrumentation::format::{LocoFormat, LongLine, Style},
    Error, Result,
};

/// A tracing layer [`Hooks::log_layers`] adds next to Loco's.
pub type BoxedLayer = Box<dyn Layer<Registry> + Sync + Send>;

// Define an enumeration for log levels
#[derive(Debug, Default, Clone, Deserialize, Serialize)]
pub enum LogLevel {
    /// The "off" level. Rails' `unknown` is above every level Loco logs at.
    #[serde(rename = "off", alias = "unknown")]
    Off,
    /// The "trace" level.
    #[serde(rename = "trace")]
    Trace,
    /// The "debug" level.
    #[serde(rename = "debug")]
    Debug,
    /// The "info" level.
    #[serde(rename = "info")]
    #[default]
    Info,
    /// The "warn" level.
    #[serde(rename = "warn")]
    Warn,
    /// The "error" level; Rails' `fatal` too, which Loco does not tell apart.
    #[serde(rename = "error", alias = "fatal")]
    Error,
}

// Define an enumeration for log formats
#[derive(Debug, Default, Clone, Deserialize, Serialize)]
pub enum Format {
    #[serde(rename = "compact")]
    #[default]
    Compact,
    #[serde(rename = "pretty")]
    Pretty,
    #[serde(rename = "json")]
    Json,
    /// Rails' development log: one block per request with its SQL, other
    /// events as their message.
    #[serde(rename = "rails")]
    Rails,
}

// Define an enumeration for log file appender rotation
#[derive(Debug, Default, Clone, Deserialize, Serialize)]
pub enum Rotation {
    #[serde(rename = "minutely")]
    Minutely,
    #[serde(rename = "hourly")]
    #[default]
    Hourly,
    #[serde(rename = "daily")]
    Daily,
    #[serde(rename = "never")]
    Never,
}

// Implement Display trait for LogLevel to enable pretty printing
impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to_variant_name(self).expect("only enum supported").fmt(f)
    }
}

// Function to initialize the logger based on the provided configuration
const MODULE_WHITELIST: &[&str] = &[
    "loco_rs",
    "loco_orm",
    "tower_http",
    "sqlx::query",
    "playground",
    "loco_gen",
];

/// The targets that log every SQL statement at DEBUG: sqlx's statement log, Loco's
/// `enable_logging` hook and loco-orm's query log. `cargo loco db` keeps them at INFO
/// unless the level is `trace` or `--verbose` is given (see [`init_for_db_command`]).
const SQL_TARGETS: &[&str] = &[
    "sqlx::query",
    "loco_rs::db",
    "loco_rs::sql",
    "loco_orm::sql",
];

/// Under `format: rails` a request's block shows its SQL, and the block
/// replaces the HTTP trace.
const RAILS_QUIET: &str = "loco_orm::sql=warn,sqlx::query=warn,loco_rs::db=warn,tower_http=warn";

/// The audit log of production write commands, kept whatever the level is.
const AUDIT_TARGET: &str = "loco_rs::audit";

/// The tracing spans for exporters, off unless `logger.spans` or `format: rails`
/// (whose lines do not show span fields).
const NO_SPANS: &str = "loco_rs::span=off,loco_orm::span=off";

// Keep nonblocking file appender work guard
static NONBLOCKING_WORK_GUARD_KEEP: OnceLock<WorkerGuard> = OnceLock::new();

/// The lines for the development log.
static DEV_LOG: OnceLock<Arc<lines::Lines<File>>> = OnceLock::new();

/// The lines for the console.
static CONSOLE: OnceLock<Arc<lines::Lines<Stdout>>> = OnceLock::new();

fn console() -> &'static Arc<lines::Lines<Stdout>> {
    CONSOLE.get_or_init(|| Arc::new(lines::Lines::new(std::io::stdout())))
}

/// Threads that write the lines while a server runs.
pub(crate) struct Batches {
    _console: Option<lines::Batch<Stdout>>,
    _dev_log: Option<lines::Batch<File>>,
}

/// Leaves writing the lines of the console and of the development log to a
/// thread each until the guard is dropped, which writes the last ones; a panic
/// writes those there are before its message, since it may abort the process.
pub(crate) fn batch() -> Batches {
    static FLUSHED: Once = Once::new();
    FLUSHED.call_once(|| {
        let next = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            let _ = CONSOLE.get().map(|lines| lines.flush());
            let _ = DEV_LOG.get().map(|lines| lines.flush());
            next(panic);
        }));
    });
    // Neither is there when no layer writes to it.
    Batches {
        _console: CONSOLE.get().and_then(lines::Lines::batch),
        _dev_log: DEV_LOG.get().and_then(lines::Lines::batch),
    }
}

///
/// Tracing filtering rules:
/// 1. if `RUST_LOG`, use that filter
/// 2. if we have a config, and in it `override_filter` use that filter (ignore
///    all else)
/// 3. take `MODULE_WHITELIST` and filter only events from these modules, use
///    `config.level` on each to filter their events
///
/// use cases:
/// 1. mostly, people will set the level and will trust *us* to decide which
///    modules to stream events from
/// 2. people who will disagree with us, will set the `override_filter`
///    permanently, or make up their own whitelist filtering (or suggest it to
///    use via PR)
/// 3. regardless of (1) and (2) operators in production, or elsewhere can
///    always use `RUST_LOG` to quickly diagnose a service
///
/// # Errors
/// Fails if cannot initialize logger or set up an appender (in case the option
/// is enabled)
pub fn init<H: Hooks>(config: &config::Logger) -> Result<()> {
    init_of(hooks_of::<H>(), config)
}

pub(crate) fn init_of(hooks: AnyApp, config: &config::Logger) -> Result<()> {
    init_for_app(hooks.app_name(), config, Extra::default())
}

/// [`init`] for a `cargo loco` command: the app's [`Hooks::log_layers`], and
/// for the development server the JSON-lines file `cargo loco logs` reads.
#[cfg(feature = "cli")]
pub(crate) fn init_for_command(hooks: AnyApp, ctx: &AppContext, server: bool) -> Result<()> {
    let dev_log = (server && ctx.environment == Environment::Development)
        .then(|| dev_log_path(&ctx.environment));
    init_for_app(
        hooks.app_name(),
        &ctx.config.logger,
        Extra {
            quiet_sql: false,
            layers: hooks.log_layers(ctx)?,
            dev_log,
        },
    )
}

/// Where the development server writes its JSON-lines log, and where
/// `cargo loco logs` reads it.
#[cfg(feature = "cli")]
pub(crate) fn dev_log_path(environment: &Environment) -> std::path::PathBuf {
    std::path::Path::new("log").join(format!("{environment}.jsonl"))
}

/// What a command adds to the configured logger.
#[derive(Default)]
struct Extra {
    /// A `db` command: the statement targets stop at INFO.
    quiet_sql: bool,
    layers: Vec<BoxedLayer>,
    dev_log: Option<std::path::PathBuf>,
}

/// [`init`] for a `cargo loco db` command: unless `verbose`, the SQL statement targets
/// stop at INFO when the level is `debug`, so `db migrate` prints its one line per
/// migration (Rails' `== 20240101000001 create_posts: migrated (0.0012s)`) instead of
/// every statement. `trace`, `RUST_LOG` and `override_filter` still show them.
///
/// # Errors
/// As [`init`].
#[cfg(all(loco_db, feature = "cli"))]
pub(crate) fn init_for_db_command(
    hooks: AnyApp,
    config: &config::Logger,
    verbose: bool,
) -> Result<()> {
    init_for_app(
        hooks.app_name(),
        config,
        Extra {
            quiet_sql: !verbose,
            ..Extra::default()
        },
    )
}

/// [`init`] for `cargo loco console`: warnings and errors only, unless the level is `trace`.
/// The prompt prints each line's SQL itself, and the first `app.get(..)` boots the router, which
/// logs every route. `RUST_LOG` and `override_filter` still show it all.
///
/// # Errors
/// As [`init`].
#[cfg(all(feature = "console", loco_db))]
pub(crate) fn init_for_console(hooks: AnyApp, config: &config::Logger) -> Result<()> {
    let mut config = config.clone();
    if !matches!(
        config.level,
        LogLevel::Trace | LogLevel::Error | LogLevel::Off
    ) {
        config.level = LogLevel::Warn;
    }
    init_of(hooks, &config)
}

/// Whether the lines for a stream are coloured: on a terminal that shows
/// colours, unless `NO_COLOR` is set.
fn colour(terminal: bool) -> bool {
    let set = |name| std::env::var_os(name).unwrap_or_default();
    terminal && set("NO_COLOR").is_empty() && set("TERM") != "dumb"
}

// The body lives outside the generic so each app does not compile its own
// copy of the subscriber stack.
fn init_for_app(app_name: &str, config: &config::Logger, extra: Extra) -> Result<()> {
    filter::install(config.filter_parameters.as_deref());
    if let Some(Outputs {
        layers,
        filter,
        late,
    }) = outputs(app_name, config, extra)?
    {
        let subscriber = tracing_subscriber::registry().with(layers).with(filter);
        if late {
            subscriber.with(late::LateFields).init();
        } else {
            subscriber.init();
        }
    }
    Ok(())
}

/// What the subscriber is made of.
struct Outputs {
    layers: Vec<BoxedLayer>,
    filter: EnvFilter,
    /// Whether spans may keep their fields until a line needs them.
    late: bool,
}

/// The configured outputs; `None` when nothing is logged.
fn outputs(app_name: &str, config: &config::Logger, extra: Extra) -> Result<Option<Outputs>> {
    let mut layers: Vec<BoxedLayer> = extra.layers;
    // An app's own layer reads a span's fields where it likes.
    let ours = layers.is_empty();
    let logging = config.enable || config.file_appender.as_ref().is_some_and(|f| f.enable);
    if logging && let Some(path) = &extra.dev_log {
        layers.extend(dev_log_layer(path));
    }

    let file = file_layer(config)?;

    if config.enable {
        // Under `--json` stdout holds the one JSON object: logs go to stderr.
        let console_layer = if crate::say::json_mode() {
            init_layer(
                std::io::stderr,
                &config.format,
                colour(std::io::stderr().is_terminal()),
            )
        } else {
            init_layer(
                lines::Shared(Arc::clone(console())),
                &config.format,
                colour(std::io::stdout().is_terminal()),
            )
        };
        layers.push(console_layer);
    }

    // `db` commands keep their statements under their own `--verbose`.
    let rails = !extra.quiet_sql && config.enable && matches!(config.format, Format::Rails);
    let targets = Targets {
        rails,
        spans: config.spans || matches!(config.format, Format::Rails),
    };
    let filter_at = |level: &LogLevel| {
        env_filter_for_app(
            app_name,
            config.override_filter.as_ref(),
            level,
            extra.quiet_sql,
            targets,
        )
    };
    let mut filter = filter_at(&config.level);
    // One filter in front of all outputs costs least, so an output has its own only
    // where the levels differ.
    let mut one_filter = true;
    if let Some((file, level)) = file {
        if layers.is_empty() {
            filter = filter_at(level);
            layers.push(file);
        } else if has_filter(config.override_filter.as_ref())
            || verbosity(level) == verbosity(&config.level)
        {
            layers.push(file);
        } else {
            one_filter = false;
            if verbosity(level) < verbosity(&config.level) {
                layers.push(file.with_filter(filter_at(level)).boxed());
            } else {
                layers = layers
                    .into_iter()
                    .map(|layer| layer.with_filter(filter_at(&config.level)).boxed())
                    .collect();
                layers.push(file);
                filter = filter_at(level);
            }
        }
    }
    if layers.is_empty() {
        return Ok(None);
    }
    // A directive may ask for a span's fields; these name targets alone.
    let late = ours
        && one_filter
        && filter
            .to_string()
            .parse::<tracing_subscriber::filter::Targets>()
            .is_ok();
    Ok(Some(Outputs {
        layers,
        filter,
        late,
    }))
}

/// The output to the log files, with its level, when it is configured.
fn file_layer(config: &config::Logger) -> Result<Option<(BoxedLayer, &LogLevel)>> {
    let Some(file_appender_config) = config.file_appender.as_ref().filter(|file| file.enable)
    else {
        return Ok(None);
    };
    let dir = file_appender_config
        .dir
        .as_ref()
        .map_or_else(|| "./logs".to_string(), ToString::to_string);

    let mut rolling_builder = tracing_appender::rolling::Builder::default()
        .max_log_files(file_appender_config.max_log_files);

    rolling_builder = match file_appender_config.rotation {
        Rotation::Minutely => {
            rolling_builder.rotation(tracing_appender::rolling::Rotation::MINUTELY)
        }
        Rotation::Hourly => rolling_builder.rotation(tracing_appender::rolling::Rotation::HOURLY),
        Rotation::Daily => rolling_builder.rotation(tracing_appender::rolling::Rotation::DAILY),
        Rotation::Never => rolling_builder.rotation(tracing_appender::rolling::Rotation::NEVER),
    };

    let file_appender = rolling_builder
        .filename_prefix(
            file_appender_config
                .filename_prefix
                .as_ref()
                .map_or_else(String::new, ToString::to_string),
        )
        .filename_suffix(
            file_appender_config
                .filename_suffix
                .as_ref()
                .map_or_else(String::new, ToString::to_string),
        )
        .build(dir)
        .map_err(Error::msg)?;

    let file_appender_layer = if file_appender_config.non_blocking {
        let (non_blocking_file_appender, work_guard) =
            tracing_appender::non_blocking(file_appender);
        NONBLOCKING_WORK_GUARD_KEEP
            .set(work_guard)
            .map_err(|_| Error::string("cannot lock for appender"))?;
        init_layer(
            non_blocking_file_appender,
            &file_appender_config.format,
            false,
        )
    } else {
        init_layer(file_appender, &file_appender_config.format, false)
    };
    Ok(Some((file_appender_layer, &file_appender_config.level)))
}

/// Builds the [`EnvFilter`] Loco applies to its tracing subscriber, following
/// the same precedence [`init`] uses: `RUST_LOG` wins, then `override_filter`,
/// then the built-in module whitelist at `level`.
///
/// Exposed as a building block so an application overriding
/// [`crate::app::Hooks::init_logger`] can reuse Loco's exact filter policy
/// while composing its own layers (e.g. adding `tracing-flame` or an OTLP
/// exporter) instead of re-deriving the whitelist by hand.
///
/// # Panics
///
/// Panics if the assembled filter directives are invalid. Unreachable in
/// practice: every directive is built from the fixed module whitelist and a
/// validated [`LogLevel`], so the constructed filter always parses.
#[must_use]
pub fn init_env_filter<H: Hooks>(override_filter: Option<&String>, level: &LogLevel) -> EnvFilter {
    init_env_filter_of(hooks_of::<H>(), override_filter, level)
}

pub(crate) fn init_env_filter_of(
    hooks: AnyApp,
    override_filter: Option<&String>,
    level: &LogLevel,
) -> EnvFilter {
    env_filter_for_app(
        hooks.app_name(),
        override_filter,
        level,
        false,
        Targets::default(),
    )
}

/// The built-in whitelist filter at `level`; with `quiet_sql` and `level` `debug`, the
/// [`SQL_TARGETS`] stay at `info`.
fn whitelist_directives(app_name: &str, level: &LogLevel, quiet_sql: bool) -> String {
    let sql_level = if quiet_sql && matches!(level, LogLevel::Debug) {
        &LogLevel::Info
    } else {
        level
    };
    MODULE_WHITELIST
        .iter()
        .filter(|m| !SQL_TARGETS.contains(m))
        .map(|m| format!("{m}={level}"))
        .chain(std::iter::once(format!("{app_name}={level}")))
        .chain(SQL_TARGETS.iter().map(|m| format!("{m}={sql_level}")))
        .chain(std::iter::once(format!("{AUDIT_TARGET}=info")))
        .collect::<Vec<_>>()
        .join(",")
}

/// How much an output at `level` writes.
const fn verbosity(level: &LogLevel) -> u8 {
    match level {
        LogLevel::Off => 0,
        LogLevel::Error => 1,
        LogLevel::Warn => 2,
        LogLevel::Info => 3,
        LogLevel::Debug => 4,
        LogLevel::Trace => 5,
    }
}

/// Whether `RUST_LOG` or the config has a filter, which is used in place of the levels.
fn has_filter(override_filter: Option<&String>) -> bool {
    override_filter.is_some() || EnvFilter::try_from_default_env().is_ok()
}

/// What the format asks of the built-in filter.
#[derive(Default, Clone, Copy)]
struct Targets {
    rails: bool,
    spans: bool,
}

fn env_filter_for_app(
    app_name: &str,
    override_filter: Option<&String>,
    level: &LogLevel,
    quiet_sql: bool,
    targets: Targets,
) -> EnvFilter {
    EnvFilter::try_from_default_env()
        .or_else(|_| {
            // user wanted a specific filter, don't care about our internal whitelist
            // or, if no override give them the default whitelisted filter (most common)
            override_filter.map_or_else(
                || {
                    let mut directives = whitelist_directives(app_name, level, quiet_sql);
                    if !targets.spans {
                        directives.push(',');
                        directives.push_str(NO_SPANS);
                    }
                    // At `warn` and below there is nothing to quiet.
                    if targets.rails && verbosity(level) > verbosity(&LogLevel::Warn) {
                        // Later directives for a target replace earlier ones.
                        directives.push(',');
                        directives.push_str(RAILS_QUIET);
                    }
                    EnvFilter::try_new(directives)
                },
                EnvFilter::try_new,
            )
        })
        .expect("logger initialization failed")
}

/// Whether an output at `level` has the text of the statements the app runs,
/// decided as [`env_filter_for_app`] does.
pub(crate) fn logs_statements(override_filter: Option<&str>, level: &LogLevel) -> bool {
    let from_env = std::env::var(EnvFilter::DEFAULT_ENV)
        .ok()
        .filter(|directives| EnvFilter::try_new(directives).is_ok());
    logs_statements_with(from_env.as_deref().or(override_filter), level)
}

fn logs_statements_with(directives: Option<&str>, level: &LogLevel) -> bool {
    let Some(directives) = directives else {
        return matches!(level, LogLevel::Debug | LogLevel::Trace);
    };
    directives
        .parse::<tracing_subscriber::filter::Targets>()
        .map_or_else(
            // Directives for spans or fields: the text may be wanted there.
            |_| {
                EnvFilter::try_new(directives)
                    .ok()
                    .and_then(|filter| filter.max_level_hint())
                    .is_none_or(|most| most >= tracing::level_filters::LevelFilter::DEBUG)
            },
            |targets| targets.would_enable("loco_rs::sql", &tracing::Level::DEBUG),
        )
}

/// Builds a single boxed tracing [`Layer`] for `make_writer` in the given
/// [`Format`], with ANSI colouring toggled by `ansi` — the same layer [`init`]
/// installs for stdout and the file appender.
///
/// Exposed as a building block so an application overriding
/// [`crate::app::Hooks::init_logger`] can attach Loco's formatted layer to a
/// custom writer (a socket, an in-memory buffer, a second sink) without
/// reimplementing the compact/pretty/json formatting choice.
///
/// The lines it writes are filtered ([`filter`]).
pub fn init_layer<W2>(
    make_writer: W2,
    format: &Format,
    ansi: bool,
) -> Box<dyn Layer<Registry> + Sync + Send>
where
    W2: for<'writer> MakeWriter<'writer> + Sync + Send + 'static,
{
    let writer = Arc::new(match format {
        Format::Pretty => filter::Filtered::pretty(make_writer),
        _ => filter::Filtered::new(make_writer),
    });
    let long: LongLine = {
        let writer = SharedWriter(Arc::clone(&writer));
        Box::new(move |meta, line| {
            // As the layer does with an error of its writer.
            let _ = writer.make_writer_for(meta).write_all(line);
        })
    };
    let writer = SharedWriter(writer);
    match format {
        Format::Compact => fmt::Layer::default()
            .with_ansi(ansi)
            .with_writer(writer)
            .fmt_fields(filter::FilteredFields)
            .compact()
            .map_event_format(|inner| LocoFormat {
                inner,
                long,
                style: Style::Plain,
            })
            .boxed(),
        Format::Pretty => fmt::Layer::default()
            .with_ansi(ansi)
            .with_writer(writer)
            .pretty()
            .map_event_format(|inner| LocoFormat {
                inner,
                long,
                style: Style::Plain,
            })
            .boxed(),
        Format::Json => fmt::Layer::default()
            .with_ansi(ansi)
            .with_writer(writer)
            .json()
            .fmt_fields(fields::JsonObject)
            .map_event_format(|inner| LocoFormat {
                inner,
                long,
                style: Style::Json,
            })
            .boxed(),
        Format::Rails => fmt::Layer::default()
            .with_ansi(ansi)
            .with_writer(writer)
            // Its lines are the event's own, and the request's block.
            .fmt_fields(filter::NoFields)
            .compact()
            .map_event_format(|inner| LocoFormat {
                inner,
                long,
                style: Style::Rails,
            })
            .boxed(),
    }
}

/// A [`MakeWriter`] with two owners.
struct SharedWriter<M>(Arc<M>);

impl<'a, M: MakeWriter<'a>> MakeWriter<'a> for SharedWriter<M> {
    type Writer = M::Writer;

    fn make_writer(&'a self) -> Self::Writer {
        self.0.make_writer()
    }

    fn make_writer_for(&'a self, meta: &tracing::Metadata<'_>) -> Self::Writer {
        self.0.make_writer_for(meta)
    }
}

/// JSON lines appended to `path`; `None`, with a warning on stderr, when the
/// file cannot be opened.
fn dev_log_layer(path: &std::path::Path) -> Option<BoxedLayer> {
    let open = || {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    };
    match open() {
        Ok(file) => {
            let lines = Arc::new(lines::Lines::new(file));
            DEV_LOG.set(Arc::clone(&lines)).ok()?;
            Some(init_layer(lines::Shared(lines), &Format::Json, false))
        }
        Err(err) => {
            crate::say::say_err!("cannot write {}: {err}", path.display());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(loco_db)]
    use std::env;
    use std::{
        io::Write,
        sync::{Arc, Mutex},
    };

    #[cfg(loco_db)]
    use serial_test::serial;

    use super::*;
    #[cfg(loco_db)]
    use crate::tests_cfg::db::AppHook;

    #[test]
    fn statements_are_written_where_their_target_is_at_debug() {
        for (directives, level, written) in [
            (None, LogLevel::Info, false),
            (None, LogLevel::Off, false),
            (None, LogLevel::Debug, true),
            (None, LogLevel::Trace, true),
            (Some("info"), LogLevel::Debug, false),
            (Some("info,loco_rs=debug"), LogLevel::Info, true),
            (Some("info,loco_rs::sql=debug"), LogLevel::Info, true),
            (Some("info,my_app=debug"), LogLevel::Info, false),
            (Some("info,[request{id=1}]=debug"), LogLevel::Info, true),
        ] {
            assert_eq!(
                logs_statements_with(directives, &level),
                written,
                "{directives:?} {level:?}"
            );
        }
    }

    #[test]
    fn a_slow_disk_loses_no_line_of_the_development_log() {
        struct Slow(std::sync::mpsc::Receiver<()>, Arc<Mutex<usize>>);
        impl Write for Slow {
            fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
                // Waits until the test lets go of the other end.
                let _ = self.0.recv();
                *self.1.lock().unwrap() += line.len();
                Ok(line.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let (disk, waits) = std::sync::mpsc::channel();
        let written = Arc::new(Mutex::new(0));
        let lines = Arc::new(lines::Lines::new(Slow(waits, written.clone())));
        let batch = lines.batch().unwrap();
        let app = std::thread::spawn(move || {
            for _ in 0..300_000 {
                lines.add(b"x\n", false).unwrap();
            }
        });
        std::thread::sleep(std::time::Duration::from_millis(200));
        let waited = !app.is_finished();
        drop(disk);
        app.join().unwrap();
        drop(batch);
        assert!(waited);
        assert_eq!(*written.lock().unwrap(), 600_000);
    }

    #[test]
    fn the_development_log_is_whole_after_a_panic_and_at_the_end() {
        let dir = tree_fs::TreeBuilder::default().create().unwrap();
        let path = dir.root.join("log/development.jsonl");
        let subscriber = Registry::default().with(dev_log_layer(&path).unwrap());
        let read = || std::fs::read_to_string(&path).unwrap();
        let batch = batch();
        tracing::subscriber::with_default(subscriber, || {
            // More than are written before the pause is over.
            for n in 0..20 {
                tracing::info!(n, "one of many");
            }
            let _ = std::panic::catch_unwind(|| panic!("the development log is flushed"));
            assert_eq!(read().lines().count(), 20);
            tracing::error!("an error is there at once");
            assert_eq!(read().lines().count(), 21);
            for n in 0..20 {
                tracing::info!(n, "one of many");
            }
        });
        drop(batch);
        assert_eq!(read().lines().count(), 41);
    }

    // A `MakeWriter` that captures everything written to it in an in-memory
    // buffer so we can inspect the *shape* of the formatted output produced
    // by `init_layer` (compact vs. pretty vs. json) without touching stdout
    // or the filesystem, and *without* installing a global subscriber.
    #[derive(Clone, Default)]
    struct BufferWriter {
        buf: Arc<Mutex<Vec<u8>>>,
    }

    impl BufferWriter {
        fn contents(&self) -> String {
            String::from_utf8(self.buf.lock().expect("lock").clone()).expect("utf8 log output")
        }
    }

    struct BufferWriterHandle(Arc<Mutex<Vec<u8>>>);

    impl Write for BufferWriterHandle {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.lock().expect("lock").extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for BufferWriter {
        type Writer = BufferWriterHandle;

        fn make_writer(&'a self) -> Self::Writer {
            BufferWriterHandle(self.buf.clone())
        }
    }

    /// The lines of an app's own output and of the log file, with the logger and
    /// the file at these levels.
    fn lines_at(level: &str, file: &str, more: &str) -> (Vec<String>, Vec<String>) {
        let dir = tree_fs::TreeBuilder::default().create().unwrap();
        let config = format!(
            "enable: false\nlevel: '{level}'\n{more}\nfile_appender: {{ enable: true, level: \
             '{file}', format: compact, rotation: never, dir: '{}', filename_prefix: app, \
             max_log_files: 1 }}",
            dir.root.display()
        );
        let config: config::Logger = serde_yaml::from_str(&config).unwrap();
        let own = BufferWriter::default();
        let extra = Extra {
            layers: vec![init_layer(own.clone(), &Format::Compact, false)],
            ..Extra::default()
        };
        let outputs = outputs("shop", &config, extra).unwrap().unwrap();
        let subscriber = tracing_subscriber::registry()
            .with(outputs.layers)
            .with(outputs.filter);
        tracing::subscriber::with_default(subscriber, || {
            tracing::error!(target: "shop", "an error");
            tracing::info!(target: "shop", "some info");
            tracing::debug!(target: "shop", "a detail");
            tracing::debug!(target: "loco_rs::sql", "a statement");
            tracing::info!(target: "loco_rs::audit", "an audit");
            tracing::error!(target: "another_crate", "not ours");
        });
        let messages = |log: &str| {
            [
                "an error",
                "some info",
                "a detail",
                "a statement",
                "an audit",
                "not ours",
            ]
            .into_iter()
            .filter(|message| log.contains(message))
            .map(ToString::to_string)
            .collect()
        };
        let file = std::fs::read_to_string(dir.root.join("app")).unwrap();
        (messages(&own.contents()), messages(&file))
    }

    #[test]
    fn the_log_file_has_a_level_of_its_own() {
        if std::env::var_os("RUST_LOG").is_some() {
            eprintln!("skipped: RUST_LOG is set, and it replaces the levels under test");
            return;
        }
        let errors = vec!["an error", "an audit"];
        let info = vec!["an error", "some info", "an audit"];
        let debug = vec![
            "an error",
            "some info",
            "a detail",
            "a statement",
            "an audit",
        ];
        for (level, file, own_lines, file_lines) in [
            ("info", "info", &info, &info),
            ("info", "error", &info, &errors),
            ("info", "debug", &info, &debug),
            ("debug", "info", &debug, &info),
        ] {
            let (own, in_file) = lines_at(level, file, "");
            assert_eq!(&own, own_lines, "logger {level}, file {file}: own");
            assert_eq!(&in_file, file_lines, "logger {level}, file {file}: file");
        }
        // A filter of the app's own holds for every output.
        let (own, in_file) = lines_at("info", "error", "override_filter: shop=info");
        assert_eq!(own, ["an error", "some info"]);
        assert_eq!(in_file, own);
    }

    /// Builds the layer for `format`, emits a single tracing event through it
    /// with a *scoped* (non-global) default subscriber, and returns whatever
    /// got written. This never touches the process-wide global subscriber
    /// (which can only be installed once), so it's safe to call from any
    /// number of tests.
    fn capture_layer_output(format: &Format) -> String {
        let writer = BufferWriter::default();
        let layer = init_layer(writer.clone(), format, false);
        let subscriber = tracing_subscriber::registry().with(layer);

        tracing::subscriber::with_default(subscriber, || {
            tracing::info!(field = "value", "hello world");
        });

        writer.contents()
    }

    #[test]
    fn the_rails_log_formats_no_field_of_a_span() {
        struct Counted(std::cell::Cell<usize>);
        impl std::fmt::Debug for Counted {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.set(self.0.get() + 1);
                f.write_str("counted")
            }
        }
        let formatted = |formats: &[Format]| {
            let writers = formats.iter().map(|_| BufferWriter::default());
            let writers: Vec<_> = writers.collect();
            let layers = formats.iter().zip(&writers);
            let layers = layers.map(|(format, writer)| init_layer(writer.clone(), format, false));
            let subscriber = tracing_subscriber::registry().with(layers.collect::<Vec<_>>());
            let value = Counted(std::cell::Cell::default());
            tracing::subscriber::with_default(subscriber, || {
                let span = tracing::info_span!("s", ?value, late = tracing::field::Empty);
                span.record("late", tracing::field::debug(&value));
                span.in_scope(|| tracing::info!("said"));
            });
            let lines: Vec<_> = writers.iter().map(BufferWriter::contents).collect();
            (value.0.get(), lines)
        };
        let (count, lines) = formatted(&[Format::Rails]);
        assert_eq!((count, lines), (0, vec!["said\n".to_string()]));
        // A log beside it still gets them.
        let (count, lines) = formatted(&[Format::Rails, Format::Compact]);
        assert_eq!(count, 2);
        assert!(lines[1].contains("value=counted late=counted"), "{lines:?}");
    }

    #[test]
    fn test_init_layer_json_emits_json_object() {
        let output = capture_layer_output(&Format::Json);
        let trimmed = output.trim();
        assert!(
            trimmed.starts_with('{') && trimmed.ends_with('}'),
            "expected a json object, got: {output}"
        );
        assert!(output.contains("hello world"), "output: {output}");
        assert!(output.contains("\"field\":\"value\""), "output: {output}");
    }

    #[test]
    fn test_init_layer_compact_emits_single_line_non_json() {
        let output = capture_layer_output(&Format::Compact);
        let trimmed = output.trim();
        assert!(!trimmed.is_empty());
        assert_eq!(
            output.lines().count(),
            1,
            "compact format should render on a single line, got: {output}"
        );
        assert!(
            !trimmed.starts_with('{'),
            "compact format should not be json, got: {output}"
        );
        assert!(output.contains("hello world"), "output: {output}");
    }

    #[test]
    fn test_init_layer_pretty_emits_multi_line() {
        let output = capture_layer_output(&Format::Pretty);
        assert!(
            output.lines().count() > 1,
            "pretty format should render across multiple lines, got: {output}"
        );
        assert!(output.contains("hello world"), "output: {output}");
    }

    #[test]
    fn a_request_line_of_any_length_is_written_whole_and_once() {
        for length in [10, 100_000] {
            let record = format!(r#"{{"event":"request","path":"/{}"}}"#, "a".repeat(length));
            let writer = BufferWriter::default();
            let layer = init_layer(writer.clone(), &Format::Json, false);
            let subscriber = tracing_subscriber::registry().with(layer);
            tracing::subscriber::with_default(subscriber, || {
                tracing::info!(target: "loco_rs::request", record = record.as_str());
            });
            assert_eq!(writer.contents(), format!("{record}\n"));
        }
    }

    #[test]
    fn a_long_request_line_hides_its_secrets_too() {
        for format in [Format::Json, Format::Rails] {
            let path = format!("/{}?password=hunter2secret", "a".repeat(100_000));
            let record = serde_json::json!({"event": "request", "method": "GET", "path": path});
            let record = record.to_string();
            let writer = BufferWriter::default();
            let subscriber =
                tracing_subscriber::registry().with(init_layer(writer.clone(), &format, false));
            tracing::subscriber::with_default(subscriber, || {
                tracing::info!(target: "loco_rs::request", record = record.as_str());
            });
            let output = writer.contents();
            assert!(output.len() > 100_000, "{format:?}: {}", output.len());
            assert!(!output.contains("hunter2secret"), "{format:?}");
        }
    }

    #[test]
    fn an_opening_quote_or_escape_does_not_hide_a_secret() {
        let filter = filter::ParameterFilter::default();
        assert_eq!(
            filter.line(r#"query=Some("token=abc&page=2")"#),
            r#"query=Some("token=[FILTERED]&page=2")"#
        );
        assert_eq!(
            filter.line(r#"{"err":"Message(\"invalid token=abc\")"}"#),
            r#"{"err":"Message(\"invalid token=[FILTERED]\")"}"#
        );
    }

    #[test]
    fn every_format_filters_secrets() {
        for format in [Format::Compact, Format::Pretty, Format::Json, Format::Rails] {
            for ansi in [false, true] {
                let writer = BufferWriter::default();
                let layer = init_layer(writer.clone(), &format, ansi);
                let subscriber = tracing_subscriber::registry().with(layer);
                tracing::subscriber::with_default(subscriber, || {
                    let span = tracing::info_span!("request", uri = "/reset?token=leak1");
                    let _entered = span.enter();
                    tracing::info!(
                        password = "leak2 words",
                        api_key = %"leak3 more",
                        kept = "shown",
                        "sent {{\"secret\":\"leak4\"}}"
                    );
                });
                let output = writer.contents();
                assert!(output.contains("[FILTERED]"), "{output}");
                assert!(output.contains("shown"), "{output}");
                for part in ["leak", "words", "more"] {
                    assert!(!output.contains(part), "{format:?} ansi={ansi}: {output}");
                }
            }
        }
    }

    #[cfg(loco_db)]
    fn restore_rust_log(original: std::result::Result<String, env::VarError>) {
        match original {
            Ok(v) => {
                // SAFETY: test-local env restore; serialized via #[serial] so
                // no other test observes `RUST_LOG` concurrently.
                unsafe { env::set_var("RUST_LOG", v) };
            }
            Err(_) => {
                // SAFETY: test-local env restore; serialized via #[serial] so
                // no other test observes `RUST_LOG` concurrently.
                unsafe { env::remove_var("RUST_LOG") };
            }
        }
    }

    #[cfg(loco_db)]
    #[test]
    #[serial(rust_log_env)]
    fn test_init_env_filter_default_whitelist_uses_configured_level() {
        let original = env::var("RUST_LOG");
        // SAFETY: test-local env setup; serialized via #[serial] so no other
        // test observes `RUST_LOG` concurrently.
        unsafe { env::remove_var("RUST_LOG") };

        let filter = init_env_filter::<AppHook>(None, &LogLevel::Warn);
        let rendered = filter.to_string();

        for module in MODULE_WHITELIST {
            assert!(
                rendered.contains(&format!("{module}=warn")),
                "expected a `{module}=warn` directive in `{rendered}`"
            );
        }
        assert!(
            rendered.contains(&format!("{}=warn", AppHook::app_name())),
            "expected an app-name directive in `{rendered}`"
        );

        restore_rust_log(original);
    }

    #[cfg(loco_db)]
    #[test]
    #[serial(rust_log_env)]
    fn test_init_env_filter_override_filter_replaces_whitelist_when_no_rust_log() {
        let original = env::var("RUST_LOG");
        // SAFETY: test-local env setup; serialized via #[serial] so no other
        // test observes `RUST_LOG` concurrently.
        unsafe { env::remove_var("RUST_LOG") };

        let override_filter = "my_crate=trace".to_string();
        let filter = init_env_filter::<AppHook>(Some(&override_filter), &LogLevel::Info);
        let rendered = filter.to_string();

        assert_eq!(rendered, "my_crate=trace");
        // the whitelist should be entirely bypassed when an override is set
        assert!(!rendered.contains("loco_rs="), "rendered: {rendered}");

        restore_rust_log(original);
    }

    #[cfg(loco_db)]
    #[test]
    #[serial(rust_log_env)]
    fn test_init_env_filter_rust_log_takes_precedence_over_override_and_whitelist() {
        let original = env::var("RUST_LOG");
        // SAFETY: test-local env setup; serialized via #[serial] so no other
        // test observes `RUST_LOG` concurrently.
        unsafe { env::set_var("RUST_LOG", "error") };

        let override_filter = "debug".to_string();
        let filter = init_env_filter::<AppHook>(Some(&override_filter), &LogLevel::Info);
        let rendered = filter.to_string();

        assert_eq!(
            rendered, "error",
            "RUST_LOG should win over override_filter"
        );

        restore_rust_log(original);
    }

    #[cfg(loco_db)]
    #[test]
    #[serial(rust_log_env)]
    fn test_db_command_filter_keeps_sql_targets_at_info_only_at_debug() {
        let original = env::var("RUST_LOG");
        // SAFETY: test-local env setup; serialized via #[serial] so no other
        // test observes `RUST_LOG` concurrently.
        unsafe { env::remove_var("RUST_LOG") };

        let quiet = env_filter_for_app("TEST", None, &LogLevel::Debug, true, Targets::default())
            .to_string();
        for target in SQL_TARGETS {
            assert!(quiet.contains(&format!("{target}=info")), "{quiet}");
        }
        assert!(quiet.contains("loco_rs=debug"), "{quiet}");
        assert!(quiet.contains("TEST=debug"), "{quiet}");

        // `--verbose`, `trace` and the server's filter leave the statements on.
        for (level, quiet_sql, want) in [
            (LogLevel::Debug, false, "debug"),
            (LogLevel::Trace, true, "trace"),
            (LogLevel::Info, true, "info"),
        ] {
            let rendered =
                env_filter_for_app("TEST", None, &level, quiet_sql, Targets::default()).to_string();
            for target in SQL_TARGETS {
                assert!(
                    rendered.contains(&format!("{target}={want}")),
                    "{level}: {rendered}"
                );
            }
        }
        assert_eq!(
            init_env_filter::<AppHook>(None, &LogLevel::Debug).to_string(),
            env_filter_for_app(
                AppHook::app_name(),
                None,
                &LogLevel::Debug,
                false,
                Targets::default()
            )
            .to_string()
        );

        // An `override_filter` is the user's own: kept as written.
        let override_filter = "sqlx::query=debug".to_string();
        let rendered = env_filter_for_app(
            "TEST",
            Some(&override_filter),
            &LogLevel::Debug,
            true,
            Targets::default(),
        )
        .to_string();
        assert_eq!(rendered, "sqlx::query=debug");

        restore_rust_log(original);
    }

    #[cfg(loco_db)]
    struct CreatePosts;

    #[cfg(loco_db)]
    impl loco_orm::migrate::Change for CreatePosts {
        fn change(&self, s: &mut loco_orm::migrate::Schema) {
            s.create_table("posts", |t| {
                t.id();
                t.string("title");
            });
        }
    }

    /// Runs one migration the way `cargo loco db migrate` does, with statement logging on
    /// (`enable_logging`), under the filter `db` commands get at `level`, and returns the
    /// log plus the progress lines.
    #[cfg(loco_db)]
    async fn migrate_under_db_command_filter(
        level: LogLevel,
        verbose: bool,
    ) -> (String, Vec<String>) {
        let writer = BufferWriter::default();
        let subscriber = tracing_subscriber::registry()
            .with(init_layer(writer.clone(), &Format::Compact, false))
            .with(env_filter_for_app(
                "TEST",
                None,
                &level,
                !verbose,
                Targets::default(),
            ));
        let guard = tracing::subscriber::set_default(subscriber);

        let mut config = crate::tests_cfg::config::test_config().database;
        config.enable_logging = true;
        let db = crate::db::connect(&config, &crate::clock::Clock::system())
            .await
            .expect("connect");
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = lines.clone();
        crate::db::with_progress(
            loco_orm::migrate::Migrator::new(
                &db,
                loco_orm::migrate::Migrations::new().add(
                    20_240_101_000_001,
                    "create_posts",
                    CreatePosts,
                ),
            ),
            move |line| sink.lock().expect("lock").push(line.to_string()),
        )
        .up()
        .await
        .expect("migrate");
        tracing::info!(target: "loco_rs::boot", "after the migration");
        db.close().await;
        drop(guard);

        let lines = lines.lock().expect("lock").clone();
        (writer.contents(), lines)
    }

    #[cfg(loco_db)]
    #[tokio::test(flavor = "current_thread")]
    #[serial(rust_log_env)]
    async fn test_db_migrate_logs_no_sql_at_debug_unless_verbose_or_trace() {
        let original = env::var("RUST_LOG");
        // SAFETY: test-local env setup; serialized via #[serial] so no other
        // test observes `RUST_LOG` concurrently.
        unsafe { env::remove_var("RUST_LOG") };

        // The development default (`level: debug`): the progress line, no statements.
        let (log, lines) = migrate_under_db_command_filter(LogLevel::Debug, false).await;
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].starts_with("== 20240101000001 create_posts: migrated ("));
        assert!(!log.contains("CREATE TABLE"), "statements logged: {log}");
        assert!(!log.contains("sqlx::query"), "statements logged: {log}");
        assert!(
            log.contains("after the migration"),
            "other events kept: {log}"
        );

        // `--verbose` and `trace` show them.
        let (log, _) = migrate_under_db_command_filter(LogLevel::Debug, true).await;
        assert!(log.contains("CREATE TABLE"), "--verbose: {log}");
        let (log, _) = migrate_under_db_command_filter(LogLevel::Trace, false).await;
        assert!(log.contains("CREATE TABLE"), "trace: {log}");

        restore_rust_log(original);
    }

    #[test]
    fn test_log_level_display() {
        assert_eq!(LogLevel::Off.to_string(), "off");
        assert_eq!(LogLevel::Trace.to_string(), "trace");
        assert_eq!(LogLevel::Debug.to_string(), "debug");
        assert_eq!(LogLevel::Info.to_string(), "info");
        assert_eq!(LogLevel::Warn.to_string(), "warn");
        assert_eq!(LogLevel::Error.to_string(), "error");
    }
}
