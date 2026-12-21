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
        ConsoleRuntime, ScriptResult,
    },
    raw, Db, Dialect,
};

use super::http;
use crate::{
    app::{AppContext, Hooks},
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
}

/// A context with its database in the session's mode, ready to move to the
/// console's thread.
pub(super) struct Prepared {
    ctx: AppContext,
    mode: Mode,
    sql: SqlLog,
    handle: tokio::runtime::Handle,
}

impl Prepared {
    /// Pins the database for `mode`. Must run on the app's runtime.
    pub(super) async fn new(mut ctx: AppContext, mode: Mode) -> Result<Self> {
        if mode != Mode::ReadWrite {
            ctx.db = ctx.db.pinned().await?;
        }
        if mode == Mode::ReadOnly {
            set_read_only(&ctx.db, true).await?;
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
        Ok(Self {
            ctx,
            mode,
            sql,
            handle: tokio::runtime::Handle::current(),
        })
    }

    pub(super) const fn environment(&self) -> &Environment {
        &self.ctx.environment
    }

    pub(super) const fn mode(&self) -> Mode {
        self.mode
    }

    /// The session, on the thread that will run it.
    pub(super) fn session<H: Hooks>(self) -> Session {
        self.session_with::<H>(|engine| crate::describe::models::<H>().register_on(engine))
    }

    /// [`Self::session`] with the models `register` adds.
    pub(super) fn session_with<H: Hooks>(self, register: impl FnOnce(&mut Engine)) -> Session {
        let runtime = ConsoleRuntime::new(self.handle, self.ctx.db.clone());
        let mut engine = console::engine();
        let protected = self.mode != Mode::ReadWrite;
        engine.register_fn("sql", move |text: &str| run_sql(text, protected));
        register(&mut engine);
        http::register(&mut engine);

        let reload = Rc::new(Cell::new(false));
        let asked = Rc::clone(&reload);
        engine.register_fn("reload", move || asked.set(true));

        let mut scope = Scope::new();
        scope.push_constant("app", http::App::new::<H>(self.ctx));
        Session {
            runtime,
            engine,
            scope,
            functions: AST::empty(),
            mode: self.mode,
            sql: self.sql,
            reload,
        }
    }
}

/// Makes the pinned transaction refuse writes in the database itself, so raw
/// SQL and the handlers `app.get(..)` runs are covered too.
async fn set_read_only(db: &Db, on: bool) -> loco_orm::Result<()> {
    let sql = match (db.dialect(), on) {
        (Dialect::Sqlite, true) => "PRAGMA query_only = 1",
        (Dialect::Sqlite, false) => "PRAGMA query_only = 0",
        (_, true) => "SET TRANSACTION READ ONLY",
        // Ends with the transaction.
        (_, false) => return Ok(()),
    };
    raw::execute(sql).run().on(db).await.map(|_| ())
}

/// Whether `message` is the database refusing a write in a read-only session.
pub(super) fn is_write_refusal(message: &str) -> bool {
    let message = message.to_ascii_lowercase();
    ["read-only", "readonly", "read only"]
        .iter()
        .any(|m| message.contains(m))
}

/// `sql("..")`: the rows of a read as maps, the count of a write.
fn run_sql(text: &str, protected: bool) -> ScriptResult<Dynamic> {
    if protected && ends_transaction(text) {
        return Err(console::error(
            "the session is one transaction; it cannot be ended or changed from SQL",
        ));
    }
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

/// Whether any statement of `text` controls the transaction or its mode. A
/// `;` inside a string only makes this stricter.
fn ends_transaction(text: &str) -> bool {
    const CONTROL: [&str; 12] = [
        "begin",
        "start",
        "commit",
        "end",
        "rollback",
        "abort",
        "savepoint",
        "release",
        "set",
        "reset",
        "pragma",
        "prepare",
    ];
    text.split(';').any(|statement| {
        let word: String = strip_comments(statement)
            .chars()
            .take_while(char::is_ascii_alphabetic)
            .collect();
        CONTROL.iter().any(|c| word.eq_ignore_ascii_case(c))
    })
}

/// `sql` without the white space and comments it starts with.
fn strip_comments(mut sql: &str) -> &str {
    loop {
        sql = sql.trim_start();
        let rest = if let Some(rest) = sql.strip_prefix("--") {
            rest.split_once('\n').map(|(_, rest)| rest)
        } else if let Some(rest) = sql.strip_prefix("/*") {
            rest.split_once("*/").map(|(_, rest)| rest)
        } else {
            return sql;
        };
        sql = rest.unwrap_or_default();
    }
}

/// The engine with its variables, on the console's thread.
pub(super) struct Session {
    runtime: ConsoleRuntime,
    engine: Engine,
    scope: Scope<'static>,
    /// The functions defined at the prompt so far.
    functions: AST,
    mode: Mode,
    sql: SqlLog,
    reload: Rc<Cell<bool>>,
}

impl Session {
    /// Evaluates `source` and hands the value to `show` (which may run SQL of
    /// its own: printing a query loads it).
    pub(super) fn eval<T>(
        &mut self,
        source: &str,
        show: impl FnOnce(&Engine, &Dynamic) -> ScriptResult<T>,
    ) -> Done<T> {
        self.take_sql();
        let started = Instant::now();
        let runtime = self.runtime.clone();
        let value = runtime.enter(|| self.eval_line(source, show));
        Done {
            value,
            elapsed: started.elapsed(),
            sql: self.take_sql(),
        }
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
                    .map_err(console::error)?;
            }
            runtime.block_on(line.release()).map_err(console::error)?;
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
        let ended = self.runtime.block_on(async {
            if self.mode == Mode::ReadOnly {
                set_read_only(db, false).await?;
            }
            db.unpin().await
        });
        // The transaction ends with the connection either way.
        if let Err(e) = ended {
            tracing::debug!(err = %e, "the console's transaction did not roll back cleanly");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transaction_control_is_found_in_any_statement() {
        for sql in [
            "COMMIT",
            " commit;",
            "SELECT 1; ROLLBACK",
            "/* x */ END",
            "-- x\nSET TRANSACTION READ WRITE",
            "PRAGMA query_only = 0",
        ] {
            assert!(ends_transaction(sql), "{sql}");
        }
        for sql in ["SELECT 1", "UPDATE posts SET title = 'x'", "", "settle"] {
            assert!(!ends_transaction(sql), "{sql}");
        }
    }

    #[test]
    fn write_refusals_of_both_databases_are_recognised() {
        assert!(is_write_refusal(
            "cannot execute INSERT in a read-only transaction"
        ));
        assert!(is_write_refusal("attempt to write a readonly database"));
        assert!(!is_write_refusal("no such table: posts"));
    }
}
