//! The scope of `Db::unprepared_statement` (Rails `connection.unprepared_statement { }`, D2146):
//! a task-local flag the statement hooks read, set for the future the scope runs.

use std::future::Future;

tokio::task_local! {
    static UNPREPARED: bool;
}

/// Whether the running task is inside an unprepared scope.
pub(crate) fn active() -> bool {
    UNPREPARED.try_with(|on| *on).unwrap_or(false)
}

/// Run `future` with statements unprepared; scopes nest.
pub(crate) async fn scope<F: Future>(future: F) -> F::Output {
    UNPREPARED.scope(true, future).await
}
