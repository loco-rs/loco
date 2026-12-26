//! Development's warning about a handler that blocks its thread.

use std::{
    future::{poll_fn, Future},
    pin::pin,
    time::{Duration, Instant},
};

use axum::{extract::Request, middleware::Next, response::Response};

/// How long a request may keep its thread without an `.await` before it is
/// worth a warning. Far above what an async handler needs, so a slow debug
/// build stays quiet.
const TOO_LONG: Duration = Duration::from_millis(250);

/// Warns when the request holds a server thread for too long. A thread that
/// is held serves nobody else, and there is one per CPU core.
///
/// Boot adds this in development only; elsewhere there is nothing to pay for.
pub async fn warn_when_blocking(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let uri = request.uri().clone();
    let (response, longest) = longest_poll(next.run(request)).await;
    if longest >= TOO_LONG {
        tracing::warn!(
            %method,
            path = uri.path(),
            blocked_ms = longest.as_millis(),
            "this request blocked a server thread; while it does, other requests wait. Move the \
             work into `tokio::task::spawn_blocking`, or into a background job"
        );
    }
    response
}

/// Runs `future` and says how long its longest stretch without giving the
/// thread back was.
async fn longest_poll<F: Future>(future: F) -> (F::Output, Duration) {
    let mut future = pin!(future);
    let mut longest = Duration::ZERO;
    poll_fn(|cx| {
        let started = Instant::now();
        let polled = future.as_mut().poll(cx);
        longest = longest.max(started.elapsed());
        polled.map(|output| (output, longest))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_time_that_holds_the_thread_counts() {
        let pause = Duration::from_millis(60);
        let (_, waiting) = longest_poll(tokio::time::sleep(pause)).await;
        assert!(waiting < pause, "{waiting:?}");

        let ((), blocking) = longest_poll(async { std::thread::sleep(pause) }).await;
        assert!(blocking >= pause, "{blocking:?}");

        let work = tokio::task::spawn_blocking(move || std::thread::sleep(pause));
        let (_, moved) = longest_poll(work).await;
        assert!(moved < pause, "{moved:?}");
    }
}
