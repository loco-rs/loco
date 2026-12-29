//! One console session: the engine, its variables and the database mode.

use std::{
    cell::Cell,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use loco_orm::{
    console::{
        self,
        rhai::{Dynamic, Engine, Map, ParseErrorType, Scope, AST},
        ConsoleRuntime, Interrupt, ScriptResult,
    },
    raw, Protection,
};

use super::{
    contain::{contain, sandbox_jobs, HeldMail, Refusals},
    http,
};
use crate::{
    app::{object::AnyApp, AppContext},
    environment::Environment,
    Result,
};

/// What a session may do to the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Every statement commits on its own.
    ReadWrite,
    /// One transaction, rolled back on exit.
    Sandbox,
    /// One read-only transaction: the database refuses writes.
    ReadOnly,
}

impl Mode {
    /// The mode of a command without a flag: read-only on production.
    pub const fn by_default(production: bool) -> Self {
        if production {
            Self::ReadOnly
        } else {
            Self::ReadWrite
        }
    }
}

impl Mode {
    /// How the database is protected; `None` when it is not.
    pub(crate) const fn protection(self) -> Option<Protection> {
        match self {
            Self::ReadWrite => None,
            Self::Sandbox => Some(Protection::Sandbox),
            Self::ReadOnly => Some(Protection::ReadOnly),
        }
    }

    /// Why this mode keeps the app's code from everything but reads. A sandbox
    /// outside production undoes only the database, as it always did.
    pub(super) fn contained(self, production: bool) -> Option<&'static str> {
        match self {
            Self::ReadOnly => Some("the session is read-only"),
            Self::Sandbox if production => {
                Some("a production sandbox is read-only outside the database")
            }
            _ => None,
        }
    }
}

/// The savepoint each line runs in when the session is one transaction, so a
/// failed statement does not leave PostgreSQL refusing the next line.
const LINE_SAVEPOINT: &str = "loco_console_line";

/// One statement a line sent.
#[derive(Debug, Clone)]
pub(super) struct Sent {
    pub sql: String,
    /// The Rails-style log line, with time and binds.
    pub line: String,
}

type SqlLog = Arc<Mutex<Vec<Sent>>>;

/// What evaluating one line gave.
pub(super) struct Done<T> {
    pub value: ScriptResult<T>,
    pub sql: Vec<Sent>,
    pub elapsed: Duration,
    /// Everything refused on the way, also when the script went on after it.
    pub refusals: Vec<String>,
    /// That mail was made and not sent.
    pub held_mail: Option<String>,
}

/// A context with its database in the session's mode, ready to move to the
/// console's thread.
pub(super) struct Prepared {
    ctx: AppContext,
    mode: Mode,
    sql: SqlLog,
    handle: tokio::runtime::Handle,
    contained: Option<Refusals>,
}

impl Prepared {
    /// Pins the database for `mode`, unless boot did, and takes the writes out
    /// of the rest of `ctx`. Must run on the app's runtime.
    pub(super) async fn new(mut ctx: AppContext, mode: Mode) -> Result<Self> {
        if let Some(protection) = mode.protection()
            && ctx.db.protection() != Some(protection)
        {
            ctx.db = ctx.db.pinned_protected(protection).await?;
        }
        let sql = SqlLog::default();
        let sink = Arc::clone(&sql);
        ctx.db.on_statement(move |event| {
            // Schema reads and the session's own savepoints are not the user's.
            let Some(line) = event.log_line() else { return };
            if event.sql().contains(LINE_SAVEPOINT) {
                return;
            }
            sink.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(Sent {
                    sql: event.sql().to_string(),
                    line,
                });
        });
        let contained = match super::held() {
            // What the app did while it started was refused too, and is not the session's.
            Some(held) => {
                for refusal in held.refusals().iter().flat_map(|r| r.take()) {
                    crate::say::say_err!("while the app started, {refusal}");
                }
                held.refusals().cloned()
            }
            None => mode
                .contained(ctx.environment == Environment::Production)
                .map(Refusals::new),
        };
        if let Some(refusals) = &contained {
            ctx = contain(ctx, refusals);
        } else if mode == Mode::Sandbox {
            ctx = sandbox_jobs(ctx);
        }
        Ok(Self {
            ctx,
            mode,
            sql,
            contained,
            handle: tokio::runtime::Handle::current(),
        })
    }

    pub(super) fn environment(&self) -> &Environment {
        &self.ctx.environment
    }

    pub(super) const fn mode(&self) -> Mode {
        self.mode
    }

    /// The session, on the thread that will run it.
    pub(super) fn session(self, hooks: AnyApp) -> Session {
        let runtime = ConsoleRuntime::new(self.handle, self.ctx.db.clone());
        let mut engine = console::engine();
        engine.register_fn("sql", run_sql);
        crate::describe::models_of(hooks).register_on(&mut engine);
        http::register(&mut engine);

        let reload = Rc::new(Cell::new(false));
        let asked = Rc::clone(&reload);
        engine.register_fn("reload", move || asked.set(true));

        let held_mail = self
            .contained
            .as_ref()
            .map(|refusals| HeldMail::of(&self.ctx, refusals));
        let mut scope = Scope::new();
        scope.push_constant(
            "app",
            http::App::new(hooks, self.ctx, self.contained.clone()),
        );
        Session {
            runtime,
            interrupt: None,
            engine,
            scope,
            functions: AST::empty(),
            mode: self.mode,
            sql: self.sql,
            reload,
            contained: self.contained,
            held_mail,
            refused: false,
            lost: None,
        }
    }
}

/// Whether `message` is the database refusing a write in a read-only session.
pub(super) fn is_write_refusal(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    ["read-only", "readonly", "read only"]
        .iter()
        .any(|m| message.contains(m))
}

/// `sql("..")`: the rows of a read as maps, the count of a write.
fn run_sql(text: &str) -> ScriptResult<Dynamic> {
    if !loco_orm::is_read_statement(text) {
        let count = console::wait(raw::execute(text).run())?;
        return Ok(i64::try_from(count).unwrap_or(i64::MAX).into());
    }
    let rows = console::wait(raw::select_all(text).run())?;
    Ok(rows
        .iter()
        .map(|row| {
            let row: Map = row
                .cells()
                .iter()
                .map(|(name, value)| (name.as_str().into(), cell(value)))
                .collect();
            Dynamic::from_map(row)
        })
        .collect::<Vec<_>>()
        .into())
}

fn cell(value: &raw::Cast) -> Dynamic {
    match value {
        raw::Cast::Null => Dynamic::UNIT,
        raw::Cast::Int(v) => (*v).into(),
        raw::Cast::Float(v) => (*v).into(),
        raw::Cast::Text(v) => v.clone().into(),
    }
}

/// The engine with its variables, on the console's thread.
pub(super) struct Session {
    runtime: ConsoleRuntime,
    interrupt: Option<Interrupt>,
    engine: Engine,
    scope: Scope<'static>,
    /// The functions defined at the prompt so far.
    functions: AST,
    mode: Mode,
    sql: SqlLog,
    reload: Rc<Cell<bool>>,
    contained: Option<Refusals>,
    held_mail: Option<HeldMail>,
    refused: bool,
    /// Why the savepoint of a line failed: the transaction around it is gone.
    lost: Option<String>,
}

impl Session {
    /// Evaluates `source` and hands the value to `show` (which may run SQL of
    /// its own: printing a query loads it).
    pub(super) fn eval<T>(
        &mut self,
        source: &str,
        show: impl FnOnce(&Engine, &Dynamic) -> ScriptResult<T>,
    ) -> Done<T> {
        if let Some(interrupt) = &self.interrupt {
            interrupt.clear();
        }
        self.take_sql();
        let started = Instant::now();
        let runtime = self.runtime.clone();
        let value = runtime.enter(|| self.eval_line(source, show));
        let elapsed = started.elapsed();
        let mut refusals = self.runtime.db().take_refusals();
        if let Some(contained) = &self.contained {
            refusals.extend(contained.take());
        }
        let held_mail = self.held_mail.as_mut().and_then(HeldMail::notice);
        self.refused |= !refusals.is_empty() || held_mail.is_some();
        Done {
            value,
            elapsed,
            sql: self.take_sql(),
            refusals,
            held_mail,
        }
    }

    /// Lets the handle returned stop the line that runs, and keeps the session.
    pub(super) fn interruptible(&mut self) -> Result<Interrupt> {
        let interrupt = self.runtime.interruptible()?;
        console::stop_on(&mut self.engine, interrupt.clone());
        self.interrupt = Some(interrupt.clone());
        Ok(interrupt)
    }

    /// Makes Ctrl-C stop the line that runs instead of the program. At the prompt the terminal
    /// hands it over as a key, so this only sees the ones in between.
    ///
    /// The signal is taken when this returns. Call it before the line editor opens: the editor
    /// puts back after each line whatever handled the signal before it.
    pub(super) fn stop_line_on_ctrl_c(&mut self) -> Result<()> {
        let interrupt = self.interruptible()?;
        let mut pressed = self.runtime.block_on(async { ctrl_c() })?;
        self.runtime.spawn(async move {
            while pressed.recv().await.is_some() {
                interrupt.set();
            }
        });
        Ok(())
    }

    /// Whether anything was refused since the session began.
    pub(super) const fn refused(&self) -> bool {
        self.refused
    }

    /// Why the database no longer protects the session. Nothing more may run.
    pub(super) fn protection_lost(&self) -> Option<String> {
        self.runtime
            .db()
            .protection_lost()
            .or_else(|| self.lost.clone())
    }

    /// Notes that a line's savepoint failed, which only happens with its
    /// transaction.
    fn lose(&mut self, error: &loco_orm::Error) {
        self.lost = Some(format!("the session's transaction is lost: {error}"));
    }

    fn eval_line<T>(
        &mut self,
        source: &str,
        show: impl FnOnce(&Engine, &Dynamic) -> ScriptResult<T>,
    ) -> ScriptResult<T> {
        let ast = self.engine.compile_with_scope(&self.scope, source)?;
        self.functions = self.functions.merge(&ast.clone_functions_only());
        let ast = self.functions.merge(&ast);

        let runtime = self.runtime.clone();
        let line = if self.mode == Mode::ReadWrite {
            None
        } else {
            Some(
                runtime
                    .block_on(runtime.db().savepoint(LINE_SAVEPOINT))
                    .inspect_err(|e| self.lose(e))
                    .map_err(console::error)?,
            )
        };
        let value = self
            .engine
            .eval_ast_with_scope::<Dynamic>(&mut self.scope, &ast)
            .and_then(|value| {
                let shown = show(&self.engine, &value)?;
                self.scope.set_value("last", value);
                Ok(shown)
            });
        if let Some(line) = line {
            // A read-only line has nothing to keep; undoing it also lets go of
            // the locks its reads took.
            if value.is_err() || self.mode == Mode::ReadOnly {
                runtime
                    .block_on(line.rollback_to())
                    .inspect_err(|e| self.lose(e))
                    .map_err(console::error)?;
            }
            runtime
                .block_on(line.release())
                .inspect_err(|e| self.lose(e))
                .map_err(console::error)?;
        }
        value
    }

    /// Whether `source` stops in the middle of something, so the prompt should
    /// read another line.
    pub(super) fn is_incomplete(&self, source: &str) -> bool {
        let Err(e) = self.engine.compile_with_scope(&self.scope, source) else {
            return false;
        };
        let at_end = e.position().line().is_none_or(|line| {
            let last = source.lines().count();
            line > last
                || (line == last
                    && e.position().position().is_none_or(|column| {
                        column
                            > source
                                .lines()
                                .last()
                                .map_or(0, |l| l.trim_end().chars().count())
                    }))
        });
        match e.err_type() {
            ParseErrorType::BadInput(_) => e.to_string().contains("not terminated"),
            ParseErrorType::UnexpectedEOF => true,
            ParseErrorType::MissingToken(..) | ParseErrorType::ExprExpected(_) => at_end,
            _ => false,
        }
    }

    /// Whether the last line called `reload()`; clears the request.
    pub(super) fn take_reload(&self) -> bool {
        self.reload.take()
    }

    fn take_sql(&self) -> Vec<Sent> {
        std::mem::take(&mut *self.sql.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Rolls the session's transaction back and gives the connection back.
    pub(super) fn close(self) {
        if self.mode == Mode::ReadWrite {
            return;
        }
        let db = self.runtime.db();
        let ended = self.runtime.block_on(db.unpin());
        // The transaction ends with the connection either way.
        if let Err(e) = ended {
            tracing::debug!(err = %e, "the console's transaction did not roll back cleanly");
        }
    }
}

#[cfg(unix)]
fn ctrl_c() -> std::io::Result<tokio::signal::unix::Signal> {
    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())
}

#[cfg(windows)]
fn ctrl_c() -> std::io::Result<tokio::signal::windows::CtrlC> {
    tokio::signal::windows::ctrl_c()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_refusals_of_both_databases_are_recognised() {
        assert!(is_write_refusal(
            "cannot execute INSERT in a read-only transaction"
        ));
        assert!(is_write_refusal("attempt to write a readonly database"));
        assert!(!is_write_refusal("no such table: posts"));
    }
}
