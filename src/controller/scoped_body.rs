//! A response body that is polled inside the request's scope.
//!
//! The router's request scope (see `scope_request`) covers the future that
//! produces the response. A streaming body (`Body::from_stream`, SSE) is
//! polled after that future returns, by hyper, so without help its ORM calls
//! would find no database in scope and [`crate::clock::now`]
//! would read the wall clock. [`ScopedBody`] re-enters the request's clock, app,
//! route table and database around every poll of the body it wraps.

use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use axum::{
    body::{Body, Bytes, HttpBody},
    response::Response,
};
use http_body::{Frame, SizeHint};

use super::scope::Scope;

/// Set on a response whose body is already scoped, so a nested request scope
/// does not wrap it a second time.
#[derive(Clone, Copy)]
struct Scoped;

/// What a streaming body runs inside of: the request's scope.
pub struct BodyScope {
    pub ctx: Arc<crate::app::AppContext>,
    pub scope: Arc<Scope>,
}

/// Whether polling `body` runs no app code: it is empty, or knows its exact
/// length.
pub fn is_complete(body: &Body) -> bool {
    body.is_end_stream() || body.size_hint().exact().is_some()
}

/// Wraps `response`'s body so every poll runs inside `scope`.
///
/// A body that is already complete is left alone: an empty one, or one that
/// knows its exact length (`Full`, which is what JSON, HTML, text and
/// redirects are). Polling those runs no app code. `Body::from_stream` and
/// SSE bodies do not know their length and are wrapped. A hand-written lazy
/// body that reports an exact length is not wrapped either.
pub fn scope_body(response: Response, scope: impl FnOnce() -> BodyScope) -> Response {
    if is_complete(response.body()) || response.extensions().get::<Scoped>().is_some() {
        return response;
    }
    let (mut parts, inner) = response.into_parts();
    parts.extensions.insert(Scoped);
    #[cfg(test)]
    WRAPS.with(|wraps| wraps.set(wraps.get() + 1));
    Response::from_parts(
        parts,
        Body::new(ScopedBody {
            inner,
            scope: scope(),
        }),
    )
}

#[cfg(test)]
thread_local! {
    /// How many bodies [`scope_body`] wrapped on this thread.
    static WRAPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many bodies [`scope_body`] has wrapped on this thread so far.
#[cfg(all(test, loco_db))]
pub(crate) fn wraps() -> usize {
    WRAPS.with(std::cell::Cell::get)
}

/// Whether [`scope_body`] wrapped `response`'s body.
#[cfg(all(test, loco_db))]
pub(crate) fn is_scoped(response: &Response) -> bool {
    response.extensions().get::<Scoped>().is_some()
}

/// A body whose frames are polled inside its [`BodyScope`].
struct ScopedBody {
    inner: Body,
    scope: BodyScope,
}

impl HttpBody for ScopedBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, axum::Error>>> {
        let this = self.get_mut();
        let (inner, scope) = (&mut this.inner, &this.scope);
        let mut poll = |cx: &mut Context<'_>| {
            scope.ctx.clock.sync_scope(|| {
                let poll = || Pin::new(&mut *inner).poll_frame(cx);
                scope.scope.clone().sync_run(poll)
            })
        };
        #[cfg(loco_db)]
        {
            // loco-orm enters its scope only around a future: a future that
            // polls the body once and is always ready is a synchronous entry.
            let scoped = scope
                .ctx
                .db
                .scope(std::future::poll_fn(|cx| Poll::Ready(poll(cx))));
            match std::future::Future::poll(std::pin::pin!(scoped), cx) {
                Poll::Ready(frame) => frame,
                Poll::Pending => Poll::Pending,
            }
        }
        #[cfg(not(loco_db))]
        {
            poll(cx)
        }
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}
