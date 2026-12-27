//! What runs when the most specific path a request matches has no route for it: none for its verb,
//! or none whose constraints pass. As in Rails, the next route that matches gets it.
//!
//! The router has chosen by then, so a request that finds its route at once pays nothing for this.

use std::sync::Arc;

use axum::{
    body::Body,
    extract::{FromRequestParts, MatchedPath, OriginalUri, RawPathParams, Request},
    http::{header, request::Parts, Extensions, HeaderValue, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::MethodRouter,
    Router,
};
use tower::ServiceExt;

use super::{compile::Test, verbs::Verbs};

/// Another path that some of a path's requests match too.
pub(super) struct Alternative {
    /// Matches the path, and answers with what the router noted down about it.
    pub(super) matcher: Router,
    /// What each of its routes asks of a request.
    pub(super) tests: Vec<Test>,
    pub(super) serves: Serves,
}

pub(super) enum Serves {
    Routes(Box<MethodRouter>),
    /// A mount, which matches its own paths.
    Mount(Router),
}

/// The paths to try after one, the most specific first.
#[derive(Clone)]
pub(super) struct Next {
    /// The verbs of the path's own routes.
    pub(super) own: Arc<[Verbs]>,
    pub(super) others: Arc<[Arc<Alternative>]>,
}

/// The routes that note down what the router finds, at the paths of one route.
pub(super) fn matcher(paths: impl IntoIterator<Item = String>) -> Router {
    paths.into_iter().fold(Router::new(), |router, path| {
        router.route(&path, axum::routing::any(noted))
    })
}

async fn noted(matched: MatchedPath, request: Request) -> Response {
    // `/posts//` names no post.
    if matched.as_str().ends_with('/') && request.uri().path().ends_with("//") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut response = StatusCode::OK.into_response();
    *response.extensions_mut() = request.into_parts().0.extensions;
    response
}

/// What `matcher` notes down for `uri`; `None` when it does not match.
async fn found(matcher: &Router, uri: Uri) -> Option<Extensions> {
    let mut request = Request::new(Body::empty());
    *request.uri_mut() = uri;
    let Ok(mut response) = matcher.clone().oneshot(request).await;
    (response.status() == StatusCode::OK).then(|| {
        // The address of the request as it came in stays.
        let mut found = std::mem::take(response.extensions_mut());
        found.remove::<OriginalUri>();
        found
    })
}

impl Next {
    /// Runs the first route that takes `request`. Otherwise `404`, or `405` when no route of any
    /// path the request matches has its verb.
    pub(super) async fn run(&self, request: Request) -> Response {
        let (mut parts, body) = request.into_parts();
        let answers_verb = self.own.iter().any(|verbs| verbs.allows(&parts.method));
        let mut verbs: Vec<Verbs> = self.own.to_vec();
        for other in &*self.others {
            let Some(found) = found(&other.matcher, parts.uri.clone()).await else {
                continue;
            };
            let mut seen = Parts::clone(&parts);
            seen.extensions.extend(found);
            let params = RawPathParams::from_request_parts(&mut seen, &()).await.ok();
            let passing = other
                .tests
                .iter()
                .filter(|test| test.passes(&seen, params.as_ref()));
            let mut takes = false;
            for test in passing {
                takes |= test.verbs.allows(&parts.method);
                verbs.push(test.verbs);
            }
            if !takes {
                continue;
            }
            parts = seen;
            let answer = match &other.serves {
                Serves::Routes(service) => {
                    let request = Request::from_parts(parts, body);
                    MethodRouter::clone(service).oneshot(request).await
                }
                Serves::Mount(router) => {
                    // It fills in the parameters itself.
                    if let Some(none) = found_nothing().await {
                        parts.extensions.extend(none);
                        parts.extensions.remove::<MatchedPath>();
                    }
                    let request = Request::from_parts(parts, body);
                    router.clone().oneshot(request).await
                }
            };
            let Ok(response) = answer;
            return response;
        }
        if answers_verb {
            return StatusCode::NOT_FOUND.into_response();
        }
        not_allowed(&verbs)
    }
}

/// What the router notes down for a path without parameters.
async fn found_nothing() -> Option<Extensions> {
    found(&matcher(["/".to_string()]), Uri::from_static("/")).await
}

/// `405`, with the verbs that are answered.
pub(super) fn not_allowed(verbs: &[Verbs]) -> Response {
    let mut allow: Vec<Method> = Vec::new();
    for method in verbs.iter().flat_map(|verbs| verbs.methods()) {
        // A GET route answers HEAD too, as axum's own `Allow` says.
        let head = (method == Method::GET).then_some(Method::HEAD);
        for method in std::iter::once(method).chain(head) {
            if !allow.contains(&method) {
                allow.push(method);
            }
        }
    }
    let allow = allow
        .iter()
        .map(Method::as_str)
        .collect::<Vec<_>>()
        .join(",");
    let mut response = StatusCode::METHOD_NOT_ALLOWED.into_response();
    if let Ok(value) = HeaderValue::from_str(&allow) {
        response.headers_mut().insert(header::ALLOW, value);
    }
    response
}
