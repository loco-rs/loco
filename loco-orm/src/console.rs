//! The scripting boundary of `cargo loco console` and `cargo loco eval`: a [Rhai](rhai) engine
//! whose functions run ORM futures.
//!
//! A script is synchronous and the ORM is not, so a registered function hands its future to
//! [`wait`], which blocks on the runtime of the [`ConsoleRuntime`] entered on this thread, with the
//! console's database in scope ([`Current`](crate::Current)): generated code names no executor.
//!
//! ```
//! # use loco_orm::console::{self, rhai, ConsoleRegister, ConsoleRuntime};
//! # use loco_orm::prelude::*;
//! struct Answers;
//!
//! impl ConsoleRegister for Answers {
//!     fn register(engine: &mut rhai::Engine) {
//!         let mut module = rhai::Module::new();
//!         module.set_native_fn("count", || {
//!             console::wait(raw::execute("SELECT 1").run()).map(|_| 42_i64)
//!         });
//!         engine.register_static_module("Answers", module.into());
//!     }
//! }
//!
//! # fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
//! let runtime = tokio::runtime::Runtime::new()?;
//! let db = runtime.block_on(Db::connect("sqlite::memory:"))?;
//! let console = ConsoleRuntime::new(runtime.handle().clone(), db);
//!
//! let mut engine = console::engine();
//! Answers::register(&mut engine);
//! let count = console.enter(|| engine.eval::<i64>("Answers::count()"))?;
//! assert_eq!(count, 42);
//! # Ok(()) }
//! ```
//!
//! What a type registers beside its own functions, so the console can show it:
//!
//! - `inspect(value) -> String`: what the prompt prints (Rails `inspect`). A query loads its first
//!   records.
//! - `to_json(value) -> Dynamic`: a map, array or scalar, what `eval --json` prints.
//! - `first_rows(value, limit) -> Map`, for a type that stands for rows: the first `limit` as
//!   `rows`, and as `more` how many it left out.
//!
//! `new` is a reserved word in Rhai, so a model builds with `Post::create(#{ .. })`.

use std::cell::RefCell;
use std::fmt::Display;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub mod model;

use ::rhai::{Dynamic, Engine, EvalAltResult, Position};
pub use model::explain;

/// The parts of [Rhai](https://rhai.rs) an extension of the console is written with. They are
/// listed rather than the crate re-exported: rustc shortens a type's name in an error only while
/// no other item an app can reach is called the same, and Rhai has a `Locked`, a `Span` and an
/// `Expression` of its own.
pub mod rhai {
    pub use ::rhai::{
        Array, Dynamic, Engine, EvalAltResult, ImmutableString, Map, Module, ParseErrorType,
        Position, Scope, AST,
    };

    /// Between [`Dynamic`] and types that implement serde's traits.
    pub mod serde {
        pub use ::rhai::serde::{from_dynamic, to_dynamic};
    }
}

use crate::exec::{Canceller, Db};
use crate::types::{Bind, LogicalType, Timestamp};

/// What a script function returns: a value, or the error the prompt prints.
pub type ScriptResult<T> = std::result::Result<T, Box<EvalAltResult>>;

/// A type that adds itself to the console's engine. `#[model]` implements it.
pub trait ConsoleRegister {
    /// Registers the type, its functions and its static module (`Post::..`) on `engine`.
    fn register(engine: &mut Engine);
}

/// Where the console's functions run: a runtime to block on and the database in scope.
#[derive(Clone)]
pub struct ConsoleRuntime {
    handle: tokio::runtime::Handle,
    db: Db,
    interrupt: Interrupt,
    canceller: Option<Canceller>,
}

/// Stops the line a console is running: set it from the task that sees Ctrl-C.
#[derive(Clone, Default)]
pub struct Interrupt(Arc<Interrupted>);

#[derive(Default)]
struct Interrupted {
    now: AtomicBool,
    wake: tokio::sync::Notify,
}

impl Interrupt {
    /// Stops the line that runs now: its statement is cancelled in the database, and the script
    /// ends with an error it cannot catch.
    pub fn set(&self) {
        self.0.now.store(true, Ordering::Release);
        self.0.wake.notify_waiters();
    }

    /// Makes ready for the next line.
    pub fn clear(&self) {
        self.0.now.store(false, Ordering::Release);
    }

    fn is_set(&self) -> bool {
        self.0.now.load(Ordering::Acquire)
    }

    /// Resolves once it is set.
    async fn wait(&self) {
        let woken = self.0.wake.notified();
        tokio::pin!(woken);
        // Registered before the look, so a `set` in between is not missed.
        woken.as_mut().enable();
        if !self.is_set() {
            woken.await;
        }
    }
}

/// How often a statement is cancelled, half a second apart, before what waits for it is given up.
const CANCELS: usize = 4;

thread_local! {
    static HERE: RefCell<Option<ConsoleRuntime>> = const { RefCell::new(None) };
}

/// Puts the runtime that was entered before back, also when the script panics.
struct Restore(Option<ConsoleRuntime>);

impl Drop for Restore {
    fn drop(&mut self) {
        let before = self.0.take();
        HERE.with(|here| *here.borrow_mut() = before);
    }
}

impl ConsoleRuntime {
    /// A console that blocks on `handle` and runs its statements on `db`.
    ///
    /// `handle` must be a runtime that is driven by other threads than the one that enters: its own
    /// workers, or a caller awaiting the console's thread.
    #[must_use]
    pub fn new(handle: tokio::runtime::Handle, db: Db) -> Self {
        Self {
            handle,
            db,
            interrupt: Interrupt::default(),
            canceller: None,
        }
    }

    /// Lets [`Interrupt::set`] on the handle returned stop what this console runs.
    ///
    /// # Errors
    /// When the database cannot be asked how to cancel its statements.
    pub fn interruptible(&mut self) -> crate::Result<Interrupt> {
        self.canceller = Some(self.handle.block_on(self.db.canceller())?);
        Ok(self.interrupt.clone())
    }

    /// Runs `task` beside the console, on its runtime.
    pub fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        drop(self.handle.spawn(task));
    }

    /// Runs `fut` until it ends or the line is interrupted. The statement is cancelled in the
    /// database and `fut` left to see its error, so the connection stays usable.
    async fn interrupted<T>(&self, fut: impl Future<Output = T>) -> Option<T> {
        if self.interrupt.is_set() {
            return None;
        }
        tokio::pin!(fut);
        tokio::select! {
            biased;
            () = self.interrupt.wait() => {}
            out = &mut fut => return Some(out),
        }
        for _ in 0..CANCELS {
            if let Some(canceller) = &self.canceller {
                canceller.cancel().await;
            }
            let ended = tokio::time::timeout(Duration::from_millis(500), &mut fut).await;
            if ended.is_ok() {
                break;
            }
        }
        None
    }

    /// The database the console's statements run on.
    #[must_use]
    pub const fn db(&self) -> &Db {
        &self.db
    }

    /// Runs `f` with this runtime as the one [`wait`] blocks on. The thread must not be one of the
    /// runtime's own.
    pub fn enter<R>(&self, f: impl FnOnce() -> R) -> R {
        let before = HERE.with(|here| here.borrow_mut().replace(self.clone()));
        let _restore = Restore(before);
        f()
    }

    /// Blocks this thread on `fut`, with the console's database in scope.
    pub fn block_on<F: Future>(&self, fut: F) -> F::Output {
        self.handle.block_on(self.db.scope(fut))
    }
}

/// Runs an ORM future from a script function: blocks on the entered [`ConsoleRuntime`], and turns the
/// error into the script's.
///
/// # Errors
/// The future's error as a script error, or a message when no console is entered on this thread.
pub fn wait<T, E: Display>(
    fut: impl IntoFuture<Output = std::result::Result<T, E>>,
) -> ScriptResult<T> {
    let mut done = None;
    let fut = fut.into_future();
    run(Box::pin(async { done = Some(fut.await) }))?;
    done.ok_or_else(|| error("the statement did not end"))?
        .map_err(error)
}

/// The part of [`wait`] that is the same for every future, so that it is compiled once.
fn run(fut: std::pin::Pin<Box<dyn Future<Output = ()> + '_>>) -> ScriptResult<()> {
    let runtime = HERE
        .with(|here| here.borrow().clone())
        .ok_or_else(|| error("no console is running on this thread"))?;
    let done = runtime.block_on(runtime.interrupted(fut));
    // Scripts cannot catch this one.
    done.ok_or_else(|| EvalAltResult::ErrorTerminated("interrupted".into(), Position::NONE).into())
}

/// Makes `engine` stop between two operations once `interrupt` is set.
pub fn stop_on(engine: &mut Engine, interrupt: Interrupt) {
    engine.on_progress(move |_| interrupt.is_set().then(|| "interrupted".into()));
}

/// A script error with `message`.
pub fn error(message: impl Display) -> Box<EvalAltResult> {
    EvalAltResult::ErrorRuntime(message.to_string().into(), Position::NONE).into()
}

/// Operations one line may run before it is stopped.
pub const MAX_OPERATIONS: u64 = 10_000_000;
/// Elements an array or a map may hold.
pub const MAX_ITEMS: usize = 1_000_000;
/// Bytes a string may hold.
pub const MAX_STRING: usize = 64 * 1024 * 1024;

/// An engine with the console's limits and the value types columns read as; models register on it
/// through [`ConsoleRegister`].
#[must_use]
pub fn engine() -> Engine {
    let mut engine = Engine::new();
    engine.set_max_operations(MAX_OPERATIONS);
    engine.set_max_call_levels(64);
    engine.set_max_string_size(MAX_STRING);
    engine.set_max_array_size(MAX_ITEMS);
    engine.set_max_map_size(MAX_ITEMS);
    // Rhai's own printer panics when the reader has gone away (`| head`).
    engine.on_print(|text| print_line(format_args!("{text}")));
    engine.on_debug(|text, source, at| match source {
        Some(source) if at.is_none() => print_line(format_args!("{source} | {text}")),
        Some(source) => print_line(format_args!("{source} @ {at:?} | {text}")),
        None if at.is_none() => print_line(format_args!("{text}")),
        None => print_line(format_args!("{at:?} | {text}")),
    });
    register_timestamp(&mut engine);
    engine
}

fn print_line(line: std::fmt::Arguments<'_>) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stdout().lock(), "{line}");
}

fn register_timestamp(engine: &mut Engine) {
    engine
        .register_type_with_name::<Timestamp>("Timestamp")
        .register_fn("now", || wait(async { crate::exec::now() }))
        .register_fn("to_string", |t: &mut Timestamp| t.to_rfc3339())
        .register_fn("inspect", |t: &mut Timestamp| t.to_rfc3339())
        .register_fn("to_json", |t: &mut Timestamp| t.to_rfc3339())
        .register_fn("==", |a: Timestamp, b: Timestamp| a == b)
        .register_fn("!=", |a: Timestamp, b: Timestamp| a != b)
        .register_fn("<", |a: Timestamp, b: Timestamp| a < b)
        .register_fn("<=", |a: Timestamp, b: Timestamp| a <= b)
        .register_fn(">", |a: Timestamp, b: Timestamp| a > b)
        .register_fn(">=", |a: Timestamp, b: Timestamp| a >= b);
}

/// A column's value as the script sees it: `NULL` is `()`, integers are `i64`, a timestamp stays a
/// `Timestamp`, a JSON document is a map, and a type Rhai has no value for is its text.
pub fn to_dynamic(bind: &Bind) -> Dynamic {
    match bind {
        Bind::Null(_) => Dynamic::UNIT,
        Bind::Bool(v) => (*v).into(),
        Bind::I16(v) => i64::from(*v).into(),
        Bind::I32(v) => i64::from(*v).into(),
        Bind::I64(v) => (*v).into(),
        Bind::F32(v) => f64::from(*v).into(),
        Bind::F64(v) => (*v).into(),
        Bind::Text(v) | Bind::Numeric(v) | Bind::Enum(_, v) => v.clone().into(),
        Bind::Bytes(v) => Dynamic::from_blob(v.clone()),
        Bind::Timestamp(v) => Dynamic::from(*v),
        Bind::NaiveDateTime(v) => v.to_string().into(),
        Bind::Date(v) => v.to_string().into(),
        Bind::Time(v) => v.to_string().into(),
        Bind::Uuid(v) => v.to_string().into(),
        Bind::Decimal(v) => Dynamic::from_decimal(*v),
        Bind::Json(v) => rhai::serde::to_dynamic(v).unwrap_or_else(|_| v.to_string().into()),
        Bind::Array(_, items) | Bind::Row(items) => {
            Dynamic::from_array(items.iter().map(to_dynamic).collect())
        }
        Bind::Pg(..) | Bind::Unencodable(_) | Bind::Held(_) => crate::inspect::literal(bind).into(),
    }
}

/// The value of a column of type `ty` from the script's: the inverse of [`to_dynamic`], also taking
/// text for a timestamp, date, time, UUID or decimal.
///
/// # Errors
/// When the value is not one the column type takes.
pub fn from_dynamic(ty: LogicalType, value: &Dynamic) -> ScriptResult<Bind> {
    let refuse = || {
        error(format!(
            "expected a value for a {ty:?} column, got {} ({value})",
            value.type_name()
        ))
    };
    if value.is_unit() {
        return Ok(Bind::Null(ty));
    }
    let integer = || value.as_int().map_err(|_| refuse());
    let text = || value.clone().into_immutable_string().map_err(|_| refuse());
    let float = || {
        value
            .as_float()
            .or_else(|_| value.as_int().map(int_to_float))
            .map_err(|_| refuse())
    };
    Ok(match ty {
        LogicalType::Bool => Bind::Bool(value.as_bool().map_err(|_| refuse())?),
        LogicalType::SmallInt => Bind::I16(integer()?.try_into().map_err(|_| refuse())?),
        LogicalType::Integer => Bind::I32(integer()?.try_into().map_err(|_| refuse())?),
        LogicalType::BigInt => Bind::I64(integer()?),
        #[allow(clippy::cast_possible_truncation, reason = "the column is a `real`")]
        LogicalType::Real => Bind::F32(float()? as f32),
        LogicalType::Double => Bind::F64(float()?),
        LogicalType::Decimal => Bind::Decimal(match (value.as_decimal(), value.as_int()) {
            (Ok(v), _) => v,
            (_, Ok(v)) => v.into(),
            // A float goes through its shortest text, so `0.1` is 0.1.
            _ => value.to_string().parse().map_err(|_| refuse())?,
        }),
        LogicalType::Text => Bind::Text(text()?.into()),
        LogicalType::Enum(name) => Bind::Enum(name, text()?.into()),
        LogicalType::Bytes => Bind::Bytes(match value.clone().into_blob() {
            Ok(blob) => blob,
            Err(_) => text()?.as_bytes().to_vec(),
        }),
        LogicalType::Timestamp => Bind::Timestamp(match value.clone().try_cast::<Timestamp>() {
            Some(at) => at,
            None => chrono::DateTime::parse_from_rfc3339(&text()?)
                .map_err(|_| refuse())?
                .to_utc(),
        }),
        LogicalType::NaiveDateTime => {
            Bind::NaiveDateTime(text()?.replace(' ', "T").parse().map_err(|_| refuse())?)
        }
        LogicalType::Date => Bind::Date(text()?.parse().map_err(|_| refuse())?),
        LogicalType::Time => Bind::Time(text()?.parse().map_err(|_| refuse())?),
        LogicalType::Uuid => Bind::Uuid(text()?.parse().map_err(|_| refuse())?),
        LogicalType::Json => Bind::Json(rhai::serde::from_dynamic(value).map_err(|_| refuse())?),
        LogicalType::Array(_) | LogicalType::Pg(_) => {
            return Err(error(format!(
                "a {ty:?} column cannot be set from the console"
            )))
        }
    })
}

#[allow(
    clippy::cast_precision_loss,
    reason = "an integer literal written for a float column"
)]
const fn int_to_float(v: i64) -> f64 {
    v as f64
}

/// Rows [`json_rows`] and [`inspect_rows`] print of an array or a query when they are given no
/// limit.
pub const DEFAULT_ROWS: usize = 100;

/// Records of a query [`inspect_rows`] prints when it is given no limit, as Rails' `inspect` does.
const DEFAULT_RECORDS: usize = 10;

/// A value ready to print, and the rows it leaves out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printed<T> {
    pub value: T,
    /// Rows beyond the limit, over all arrays and queries in the value.
    pub more: u64,
}

/// `value` as JSON: a registered type through its `to_json`, arrays and maps element by element.
///
/// # Errors
/// When a type registers no `to_json`, or it fails.
pub fn json(engine: &Engine, value: &Dynamic) -> ScriptResult<serde_json::Value> {
    json_part(engine, value, usize::MAX, &mut 0)
}

/// [`json`] with at most `limit` rows ([`DEFAULT_ROWS`] when it is `None`) of each array and query.
///
/// # Errors
/// As [`json`].
pub fn json_rows(
    engine: &Engine,
    value: &Dynamic,
    limit: Option<usize>,
) -> ScriptResult<Printed<serde_json::Value>> {
    let mut more = 0;
    let value = json_part(engine, value, limit.unwrap_or(DEFAULT_ROWS), &mut more)?;
    Ok(Printed { value, more })
}

fn json_part(
    engine: &Engine,
    value: &Dynamic,
    limit: usize,
    more: &mut u64,
) -> ScriptResult<serde_json::Value> {
    use serde_json::Value;
    if value.is_unit() {
        return Ok(Value::Null);
    }
    if let Some(items) = value.read_lock::<rhai::Array>() {
        *more += left_out(items.len(), limit);
        let items: ScriptResult<Vec<_>> = items
            .iter()
            .take(limit)
            .map(|v| json_part(engine, v, limit, more))
            .collect();
        return items.map(Value::Array);
    }
    if let Some(map) = value.read_lock::<rhai::Map>() {
        return map
            .iter()
            .map(|(k, v)| Ok((k.to_string(), json_part(engine, v, limit, more)?)))
            .collect::<ScriptResult<serde_json::Map<_, _>>>()
            .map(Value::Object);
    }
    if let Ok(v) = value.as_decimal() {
        return Ok(Value::String(v.to_string()));
    }
    if let Ok(v) = rhai::serde::from_dynamic::<Value>(value) {
        return Ok(v);
    }
    if limit < usize::MAX
        && let Some(rows) = first_rows(engine, value, limit, more)?
    {
        return json(engine, &rows.into());
    }
    let shown = method(engine, "to_json", value)?;
    if shown.type_id() == value.type_id() {
        return Ok(Value::String(shown.to_string()));
    }
    // What is in a record is its value, not rows: whole.
    json(engine, &shown)
}

fn left_out(len: usize, limit: usize) -> u64 {
    u64::try_from(len.saturating_sub(limit)).unwrap_or(u64::MAX)
}

/// The first `limit` rows of a type that stands for rows; `None` for any other.
fn first_rows(
    engine: &Engine,
    value: &Dynamic,
    limit: usize,
    more: &mut u64,
) -> ScriptResult<Option<rhai::Array>> {
    let mut scope = rhai::Scope::new();
    scope.push_dynamic("it", value.clone());
    scope.push("limit", i64::try_from(limit).unwrap_or(i64::MAX));
    let page = engine.eval_expression_with_scope::<rhai::Map>(&mut scope, "it.first_rows(limit)");
    let mut page = match page {
        Ok(page) => page,
        Err(e) if matches!(*e, EvalAltResult::ErrorFunctionNotFound(..)) => return Ok(None),
        Err(e) => return Err(e),
    };
    let left = page.get("more").and_then(|more| more.as_int().ok());
    *more += left.and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
    Ok(page.remove("rows").and_then(Dynamic::try_cast))
}

/// `value` as the prompt prints it (Rails `inspect`): strings quoted, `nil` for `()`, a registered
/// type through its `inspect`.
///
/// # Errors
/// When a type's `inspect` fails (a query that does not run).
pub fn inspect(engine: &Engine, value: &Dynamic) -> ScriptResult<String> {
    inspect_part(engine, value, None, &mut 0)
}

/// [`inspect`] with at most `limit` rows of each array and query, and how many are left out. When
/// it is `None`, that is [`DEFAULT_ROWS`] of an array, and of a query the 10 records Rails prints.
///
/// # Errors
/// As [`inspect`].
pub fn inspect_rows(
    engine: &Engine,
    value: &Dynamic,
    limit: Option<usize>,
) -> ScriptResult<Printed<String>> {
    let limits = Limits {
        items: limit.unwrap_or(DEFAULT_ROWS),
        records: limit.unwrap_or(DEFAULT_RECORDS),
    };
    let mut more = 0;
    let value = inspect_part(engine, value, Some(limits), &mut more)?;
    Ok(Printed { value, more })
}

#[derive(Clone, Copy)]
struct Limits {
    items: usize,
    records: usize,
}

fn inspect_part(
    engine: &Engine,
    value: &Dynamic,
    limits: Option<Limits>,
    more: &mut u64,
) -> ScriptResult<String> {
    if value.is_unit() {
        return Ok("nil".to_owned());
    }
    if let Some(items) = value.read_lock::<rhai::Array>() {
        let limit = limits.map_or(usize::MAX, |limits| limits.items);
        let left = left_out(items.len(), limit);
        *more += left;
        let mut shown = items
            .iter()
            .take(limit)
            .map(|v| inspect_part(engine, v, limits, more))
            .collect::<ScriptResult<Vec<_>>>()?;
        if left > 0 {
            shown.push("..".to_owned());
        }
        return Ok(format!("[{}]", shown.join(", ")));
    }
    if let Some(map) = value.read_lock::<rhai::Map>() {
        let items: ScriptResult<Vec<_>> = map
            .iter()
            .map(|(k, v)| Ok(format!("{k}: {}", inspect_part(engine, v, limits, more)?)))
            .collect();
        return Ok(format!("#{{{}}}", items?.join(", ")));
    }
    if let Some(text) = value.read_lock::<rhai::ImmutableString>() {
        return Ok(crate::inspect::string(&text));
    }
    if value.is_int()
        || value.is_float()
        || value.is_bool()
        || value.is_char()
        || value.is_decimal()
    {
        return Ok(value.to_string());
    }
    if let Some(limits) = limits {
        let mut left = 0;
        if let Some(rows) = first_rows(engine, value, limits.records, &mut left)? {
            *more += left;
            let mut shown = rows
                .iter()
                .map(|row| inspect(engine, row))
                .collect::<ScriptResult<Vec<_>>>()?;
            if left > 0 {
                shown.push("..".to_owned());
            }
            return Ok(format!("[{}]", shown.join(", ")));
        }
    }
    match method(engine, "inspect", value) {
        Ok(text) => Ok(text.to_string()),
        Err(e) if matches!(*e, EvalAltResult::ErrorFunctionNotFound(..)) => Ok(value.to_string()),
        Err(e) => Err(e),
    }
}

/// `value.name()` of a registered type.
fn method(engine: &Engine, name: &str, value: &Dynamic) -> ScriptResult<Dynamic> {
    let mut scope = rhai::Scope::new();
    scope.push_dynamic("it", value.clone());
    engine.eval_expression_with_scope(&mut scope, &format!("it.{name}()"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Decimal;

    fn round_trip(ty: LogicalType, bind: &Bind) {
        assert_eq!(
            &from_dynamic(ty, &to_dynamic(bind)).expect("converts back"),
            bind
        );
    }

    #[test]
    fn column_values_round_trip() {
        round_trip(LogicalType::Text, &Bind::Null(LogicalType::Text));
        round_trip(LogicalType::Bool, &Bind::Bool(true));
        round_trip(LogicalType::SmallInt, &Bind::I16(-3));
        round_trip(LogicalType::Integer, &Bind::I32(7));
        round_trip(LogicalType::BigInt, &Bind::I64(i64::MAX));
        round_trip(LogicalType::Double, &Bind::F64(1.5));
        round_trip(LogicalType::Text, &Bind::Text("a 'b'".into()));
        round_trip(LogicalType::Bytes, &Bind::Bytes(vec![0, 255]));
        round_trip(LogicalType::Decimal, &Bind::Decimal(Decimal::new(1999, 2)));
        round_trip(
            LogicalType::Date,
            &Bind::Date("2024-02-29".parse().unwrap()),
        );
        round_trip(LogicalType::Time, &Bind::Time("10:20:30".parse().unwrap()));
        round_trip(
            LogicalType::NaiveDateTime,
            &Bind::NaiveDateTime("2024-02-29T10:20:30".parse().unwrap()),
        );
        round_trip(
            LogicalType::Timestamp,
            &Bind::Timestamp("2024-02-29T10:20:30Z".parse().unwrap()),
        );
        round_trip(
            LogicalType::Json,
            &Bind::Json(serde_json::json!({"a": [1, null, "x"]})),
        );
    }

    #[test]
    fn a_value_the_column_does_not_take_is_refused() {
        let text = Dynamic::from("x");
        let e = from_dynamic(LogicalType::Integer, &text).unwrap_err();
        assert!(e.to_string().contains("Integer"), "{e}");
        assert!(from_dynamic(LogicalType::SmallInt, &70_000_i64.into()).is_err());
        assert_eq!(
            from_dynamic(LogicalType::Decimal, &"0.10".into()).unwrap(),
            Bind::Decimal(Decimal::new(10, 2))
        );
    }

    #[test]
    fn values_print_as_rails_and_as_json() {
        let engine = engine();
        let value: Dynamic = engine.eval(r#"[1, "a\"b", (), #{k: true}, 1.5]"#).unwrap();
        assert_eq!(
            inspect(&engine, &value).unwrap(),
            r#"[1, "a\"b", nil, #{k: true}, 1.5]"#
        );
        assert_eq!(
            json(&engine, &value).unwrap(),
            serde_json::json!([1, "a\"b", null, {"k": true}, 1.5])
        );
        let at = Dynamic::from("2024-02-29T10:20:30Z".parse::<Timestamp>().unwrap());
        assert_eq!(
            json(&engine, &at).unwrap(),
            serde_json::json!("2024-02-29T10:20:30+00:00")
        );
    }

    #[test]
    fn a_runaway_script_is_stopped() {
        let e = engine().eval::<()>("loop {}").unwrap_err();
        assert!(matches!(*e, EvalAltResult::ErrorTooManyOperations(_)));
    }

    #[test]
    fn waiting_outside_a_console_is_an_error() {
        let e = wait(async { Ok::<_, crate::error::Error>(1) }).unwrap_err();
        assert!(e.to_string().contains("no console"), "{e}");
    }
}
