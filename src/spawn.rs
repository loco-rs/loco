//! [`spawn`]: `tokio::spawn` that keeps the caller's database.

use std::future::Future;

/// Spawns a task that runs on the caller's database.
///
/// Use it in app code in place of [`tokio::spawn`]. A tokio task does not
/// inherit the caller's task-local state, so a future spawned with
/// `tokio::spawn` from a request, job or task loses the app's database scope
/// and its ORM calls fall back to the process default. `spawn` takes the
/// database the caller's ORM calls run on ([`loco_orm::Current::db`]) and runs
/// the future inside it.
///
/// Inside a `transaction(..)` block the task gets the pool behind the
/// transaction, not the transaction itself: it runs on its own connection and
/// does not see the block's uncommitted writes. With no database in scope and
/// no process default, it is plain `tokio::spawn`.
///
/// ```rust,ignore
/// loco_rs::spawn(async move {
///     let db = Current::get()?; // the spawning handler's database, not the default
///     let post = Post::find(id, &db).await?;
///     notify(&post).await
/// });
/// ```
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    #[cfg(loco_db)]
    if let Some(db) = loco_orm::Current::db() {
        return tokio::spawn(async move { db.scope(fut).await });
    }
    tokio::spawn(fut)
}
