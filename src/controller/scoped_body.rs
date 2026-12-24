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
    task::{Context, Poll},
};

use axum::{
    body::{Body, Bytes, HttpBody},
    response::Response,
};
use http_body::{Frame, SizeHint};

use crate::{clock::Clock, controller::routing::RouteTable};

/// Set on a response whose body is already scoped, so a nested request scope
/// does not wrap it a second time.
#[derive(Clone, Copy)]
struct Scoped;

/// What a streaming body runs inside of: the request's scope.
#[derive(Clone)]
pub struct BodyScope {
    pub clock: Clock,
    pub routes: RouteTable,
    pub ctx: std::sync::Arc<crate::app::AppContext>,
    #[cfg(loco_db)]
    pub db: loco_orm::Db,
    #[cfg(loco_db)]
    pub(crate) attachments: std::sync::Arc<crate::attachments::Service>,
}

/// Wraps `response`'s body so every poll runs inside `scope`.
///
/// A body that is already complete is left alone: an empty one, or one that
/// knows its exact length (`Full`, which is what JSON, HTML, text and
/// redirects are). Polling those runs no app code. `Body::from_stream` and
/// SSE bodies do not know their length and are wrapped. A hand-written lazy
/// body that reports an exact length is not wrapped either.
pub fn scope_body(response: Response, scope: BodyScope) -> Response {
    let body = response.body();
    if body.is_end_stream()
        || body.size_hint().exact().is_some()
        || response.extensions().get::<Scoped>().is_some()
    {
        return response;
    }
    let (mut parts, inner) = response.into_parts();
    parts.extensions.insert(Scoped);
    #[cfg(test)]
    WRAPS.with(|wraps| wraps.set(wraps.get() + 1));
    Response::from_parts(parts, Body::new(ScopedBody { inner, scope }))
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
            scope.clock.sync_scope(|| {
                crate::controller::scope::sync_with_routes(scope.routes.clone(), || {
                    crate::controller::scope::sync_with_context(scope.ctx.clone(), || {
                        Pin::new(&mut *inner).poll_frame(cx)
                    })
                })
            })
        };
        #[cfg(loco_db)]
        {
            // loco-orm enters its scope only around a future: a future that
            // polls the body once and is always ready is a synchronous entry.
            let scoped = scope.attachments.clone().scope(
                scope
                    .db
                    .scope(std::future::poll_fn(|cx| Poll::Ready(poll(cx)))),
            );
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
