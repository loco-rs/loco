//! `load_async` (Rails `Relation#load_async`): start a query in the background and
//! collect it later.
//!
//! Rails schedules the query on a thread pool, hands back the relation marked `loaded?`
//! and `scheduled?`, and blocks on first read. The Rust shape is a handle: [`Loading`].
//! There is no ambient connection to borrow from a pool, so the executor is an argument:
//!
//! - on a [`Db`](crate::Db) pool that can run statements concurrently, the query is spawned
//!   on the runtime at once (`scheduled?` is true until the rows are taken);
//! - in a transaction or a savepoint the query runs at the call, as in Rails: the handle holds the rows as they
//!   were then, also after a rollback. `scheduled?` stays true until they are read;
//! - on a pool whose asynchronous queries are off ([`ConnectOptions::async_queries`](crate::ConnectOptions::async_queries),
//!   Rails' `async_query_executor = nil`) it is a plain load at the call, never scheduled;
//! - on a connection, a pool of one (an in-memory SQLite database) or a test's fixture transaction the query runs when
//!   the handle is first read.
//!
//! Reading is `.get().await` (the rows, kept in the handle: Rails `to_a`), or
//! `.wait().await` (consume). Two handles read together are `tokio::join!(a.get(), b.get())`.

use std::future::Future;
use std::pin::Pin;

use tokio::task::JoinHandle;

use crate::error::{Error, Result};
use crate::exec::{Executor, Run};
use crate::load::LoadSet;
use crate::model::Model;
use crate::query::Query;

type Lazy<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

enum State<'a, T> {
    /// Running on the runtime.
    Running(JoinHandle<Result<T>>),
    /// Will run on first read, on the caller's connection.
    Lazy(Lazy<'a, T>),
    /// Run at the call, in a transaction; not read yet.
    Fetched(T),
    /// Loaded and kept.
    Ready(T),
    /// `reset`, or the error was handed out.
    Reset,
}

/// A query started with [`Query::load_async`]: its rows are on the way.
#[must_use = "a Loading does nothing useful unless read with `get` or `wait`"]
pub struct Loading<'a, T> {
    state: State<'a, T>,
    /// Loaded at the call, with no executor (Rails' null executor): `is_async` is false.
    foreground: bool,
    /// The executor scope the query was started in ([`Db::with_executor`](crate::Db::with_executor)): once it ends the
    /// query is cancelled (Rails `FutureResult::Canceled`).
    session: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl<T> Loading<'_, T> {
    /// Whether the rows have not been read yet (Rails `scheduled?`): true from the call to
    /// `load_async` until `get` or `wait` returns them.
    pub const fn is_scheduled(&self) -> bool {
        matches!(
            self.state,
            State::Running(_) | State::Lazy(_) | State::Fetched(_)
        )
    }

    /// Whether the rows are, or will be, there (Rails `loaded?`): true after `load_async`,
    /// false after [`reset`](Self::reset).
    pub const fn loaded(&self) -> bool {
        !matches!(self.state, State::Reset)
    }

    /// Whether the query ran, or will run, as an asynchronous one (Rails' event payload `async`): not after
    /// [`Query::load_now`], in a transaction, or on a pool with asynchronous queries off.
    pub const fn is_async(&self) -> bool {
        !self.foreground
    }

    /// Whether the query runs in the background rather than on first read.
    pub const fn is_background(&self) -> bool {
        matches!(self.state, State::Running(_))
    }

    /// Forget the query and any rows (Rails `reset`): a running query is cancelled.
    pub fn reset(&mut self) {
        if let State::Running(handle) = &self.state {
            handle.abort();
        }
        self.state = State::Reset;
    }

    /// The rows, waiting for the query if it has not finished (Rails `to_a`). The rows stay
    /// in the handle, so a second read sends nothing. An error is returned once; the handle
    /// is then reset.
    pub async fn get(&mut self) -> Result<&T> {
        if self
            .session
            .as_ref()
            .is_some_and(|open| !open.load(std::sync::atomic::Ordering::Relaxed))
            && !matches!(self.state, State::Ready(_) | State::Fetched(_))
        {
            if let State::Running(handle) = &self.state {
                handle.abort();
            }
            self.state = State::Reset;
            return Err(Error::AsyncCanceled);
        }
        match std::mem::replace(&mut self.state, State::Reset) {
            State::Running(handle) => {
                let result = match handle.await {
                    Ok(result) => result,
                    // A panic in the query task is the caller's panic, as with a foreground load.
                    Err(e) if e.is_panic() => std::panic::resume_unwind(e.into_panic()),
                    Err(e) => {
                        return Err(Error::Configuration(format!(
                            "load_async: the query task was cancelled: {e}"
                        )));
                    }
                };
                self.state = State::Ready(result?);
            }
            State::Lazy(query) => self.state = State::Ready(query.await?),
            State::Ready(rows) | State::Fetched(rows) => self.state = State::Ready(rows),
            State::Reset => {
                return Err(Error::Configuration(
                    "load_async: the handle was reset".to_owned(),
                ));
            }
        }
        match &self.state {
            State::Ready(rows) => Ok(rows),
            _ => Err(Error::Configuration(
                "load_async: nothing loaded".to_owned(),
            )),
        }
    }

    /// The rows, consuming the handle.
    pub async fn wait(mut self) -> Result<T> {
        self.get().await?;
        match std::mem::replace(&mut self.state, State::Reset) {
            State::Ready(rows) => Ok(rows),
            _ => Err(Error::Configuration(
                "load_async: nothing loaded".to_owned(),
            )),
        }
    }
}

impl<'a, T: Send + 'a> Loading<'a, T> {
    /// Rails `Promise#then`: a handle for `f` applied to the result once it is there. The query
    /// keeps running in the background; `f` runs when the new handle is read, and not at all if the
    /// query failed (the error is what the read returns). Chains: `a.then(f).then(g)`.
    pub fn then<U: Send + 'a>(self, f: impl FnOnce(T) -> U + Send + 'a) -> Loading<'a, U> {
        let foreground = self.foreground;
        Loading {
            state: State::Lazy(Box::pin(async move { self.wait().await.map(f) })),
            foreground,
            session: None,
        }
    }
}

impl<T> Drop for Loading<'_, T> {
    fn drop(&mut self) {
        if let State::Running(handle) = &self.state {
            handle.abort();
        }
    }
}

impl<T: Send + 'static> Loading<'_, Vec<T>> {
    /// How many rows (Rails `size` on a loaded relation): the query's own, no `COUNT`.
    pub async fn size(&mut self) -> Result<usize> {
        Ok(self.get().await?.len())
    }

    /// Whether there are no rows (Rails `empty?` on a loaded relation).
    pub async fn is_empty(&mut self) -> Result<bool> {
        Ok(self.get().await?.is_empty())
    }
}

impl<M: Model> Loading<'_, Vec<M>> {
    /// The value of `column` in every row (Rails `pluck` on a relation that `load_async` loaded): waits for the query and
    /// reads its records, no statement of its own.
    ///
    /// # Errors
    /// The query's own, and `Decode` when a row holds NULL in a column typed NOT NULL.
    pub async fn pluck<C: crate::model::Column<Model = M>>(
        &mut self,
        column: C,
    ) -> Result<Vec<<C::Null as crate::types::Nullability>::Wrap<C::Type>>> {
        super::loaded::pluck_rows(self.get().await?, column)
    }
}

/// Start `$body` on the executor in scope ([`Current`](crate::exec::Current), or `.on(&e)`):
/// spawned against an owned pool in the background when that pool can run statements
/// concurrently and a Tokio runtime is running, at the call in a transaction or on a pool with asynchronous queries off,
/// otherwise run on first read. `$body` is written
/// once, over the executor named `$ex`; `check` refuses a joinable transaction first.
macro_rules! spawn_or_lazy {
    ($check:literal, |$ex:ident| $body:expr) => {
        crate::exec::Run::__new(async move {
            let cur = crate::exec::Current::get()?;
            if $check {
                crate::exec::check_async_allowed(&cur)?;
            }
            let session = crate::exec::session_of(&cur);
            if let Some(scheduled) = crate::exec::runs_at_call(&cur) {
                let $ex = &cur;
                let rows = $body?;
                return Ok(Loading {
                    state: if scheduled {
                        State::Fetched(rows)
                    } else {
                        State::Ready(rows)
                    },
                    foreground: true,
                    session,
                });
            }
            let state = match crate::exec::background_pool(&cur)
                .filter(|_| tokio::runtime::Handle::try_current().is_ok())
            {
                Some(owned) => State::Running(tokio::spawn(async move {
                    let $ex = &crate::exec::AsyncLoad::over(&owned);
                    $body
                })),
                None => State::Lazy(Box::pin(async move {
                    let $ex = &crate::exec::AsyncLoad::over(&cur);
                    $body
                })),
            };
            Ok(Loading {
                state,
                foreground: false,
                session,
            })
        })
    };
}

#[loco_orm_macros::terminals]
impl<M: Model, S, L> Query<M, S, L> {
    /// Start loading the rows in the background (Rails `load_async`); read them with
    /// [`Loading::get`]. See the module docs for how this maps to Rails' promise.
    pub fn load_async(
        self,
    ) -> Run<impl Future<Output = Result<Loading<'static, Vec<L::Output>>>> + Send>
    where
        L: LoadSet<M> + Send + 'static,
        L::Output: Send + 'static,
        Self: Send + 'static,
    {
        spawn_or_lazy!(false, |ex| self.__in_all(ex).await)
    }

    /// Load the rows now and return them as a handle that is not scheduled: what `load_async`
    /// is under Rails' null executor (`ActiveRecord.async_query_executor = nil`).
    pub async fn load_now<E: Executor>(self, db: &E) -> Result<Loading<'static, Vec<L::Output>>>
    where
        L: LoadSet<M>,
    {
        Ok(Loading {
            state: State::Ready(self.__in_all(db).await?),
            foreground: true,
            session: None,
        })
    }

    /// Start counting in the background (Rails `async_count`).
    pub fn count_async(self) -> Run<impl Future<Output = Result<Loading<'static, i64>>> + Send>
    where
        L: LoadSet<M>,
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_count(ex).await)
    }

    /// Start asking whether any row matches in the background (Rails `async_exists?`).
    pub fn exists_async(self) -> Run<impl Future<Output = Result<Loading<'static, bool>>> + Send>
    where
        L: LoadSet<M>,
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_exists(ex).await)
    }
}

impl<M: Model, S: 'static, L> Query<M, S, L> {
    /// Start `SUM(expr)` in the background (Rails `async_sum`).
    pub fn sum_async<X, I>(
        self,
        expr: X,
    ) -> Run<
        impl Future<
                Output = Result<Loading<'static, Option<<X::Type as crate::expr::Summable>::Sum>>>,
            > + Send,
    >
    where
        L: LoadSet<M>,
        X: crate::expr::IntoExpr + Send + 'static,
        X::Type: crate::expr::Summable,
        <X::Type as crate::expr::Summable>::Sum: Send + 'static,
        X::Scope: crate::scope::Within<S, I>,
        I: Send + 'static,
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_sum(expr, ex).await)
    }

    /// Start `MIN(expr)` in the background (Rails `async_minimum`).
    pub fn minimum_async<X, I>(
        self,
        expr: X,
    ) -> Run<impl Future<Output = Result<Loading<'static, Option<X::Type>>>> + Send>
    where
        L: LoadSet<M>,
        X: crate::expr::IntoExpr + Send + 'static,
        X::Type: Send + 'static,
        X::Scope: crate::scope::Within<S, I>,
        I: Send + 'static,
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_minimum(expr, ex).await)
    }

    /// Start `MAX(expr)` in the background (Rails `async_maximum`).
    pub fn maximum_async<X, I>(
        self,
        expr: X,
    ) -> Run<impl Future<Output = Result<Loading<'static, Option<X::Type>>>> + Send>
    where
        L: LoadSet<M>,
        X: crate::expr::IntoExpr + Send + 'static,
        X::Type: Send + 'static,
        X::Scope: crate::scope::Within<S, I>,
        I: Send + 'static,
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_maximum(expr, ex).await)
    }

    /// Start `AVG(expr)` in the background (Rails `async_average`).
    pub fn average_async<X, I>(
        self,
        expr: X,
    ) -> Run<impl Future<Output = Result<Loading<'static, Option<f64>>>> + Send>
    where
        L: LoadSet<M>,
        X: crate::expr::IntoExpr + Send + 'static,
        X::Type: crate::expr::Summable,
        X::Scope: crate::scope::Within<S, I>,
        I: Send + 'static,
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_average(expr, ex).await)
    }
}

impl<M: crate::model::Keyed, S, L> Query<M, S, L> {
    /// Start reading the keys in the background (Rails `async_ids`).
    pub fn ids_async(
        self,
    ) -> Run<impl Future<Output = Result<Loading<'static, Vec<M::Key>>>> + Send>
    where
        L: LoadSet<M>,
        M::Key: Send + 'static,
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_ids(ex).await)
    }
}

impl<T: crate::raw::FromRow + Send + 'static> crate::raw::RawQuery<T> {
    /// Start the statement in the background (Rails `async_find_by_sql`; `async_count_by_sql` is this
    /// over `(i64,)`).
    pub fn load_async(self) -> Run<impl Future<Output = Result<Loading<'static, Vec<T>>>> + Send> {
        spawn_or_lazy!(true, |ex| self.__in_all(ex).await)
    }
}

impl<S: Send + 'static, T: Send + 'static> crate::query::Select<S, T> {
    /// Start reading the selected values in the background (Rails `async_pluck`).
    pub fn load_async(self) -> Run<impl Future<Output = Result<Loading<'static, Vec<T>>>> + Send>
    where
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_all(ex).await)
    }

    /// Start reading the first selected row in the background (Rails `async_pick`).
    pub fn first_async(
        self,
    ) -> Run<impl Future<Output = Result<Loading<'static, Option<T>>>> + Send>
    where
        Self: Send + 'static,
    {
        spawn_or_lazy!(true, |ex| self.__in_first(ex).await)
    }
}
