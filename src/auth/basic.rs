//! HTTP Basic authentication ([RFC 7617]) for a group of routes.
//!
//! [`BasicAuth`] is a Tower layer for [`Routes::layer`]. It suits an admin
//! page, a staging site or an internal endpoint that needs one shared username
//! and password, and no users table.
//!
//! ```rust
//! use loco_rs::{auth::basic::BasicAuth, prelude::*};
//!
//! async fn dashboard() -> Result<Response> {
//!     format::text("admin")
//! }
//!
//! fn routes(password: &str) -> Routes {
//!     Routes::new()
//!         .prefix("admin")
//!         .add("/", get(dashboard))
//!         .layer(BasicAuth::new("admin", password).realm("Admin"))
//! }
//! ```
//!
//! Only routes added **before** `.layer(...)` are protected.
//!
//! Basic credentials are base64, not encrypted: serve these routes over HTTPS
//! only, and read the password from `ctx.config`, never from source code.
//!
//! [RFC 7617]: https://www.rfc-editor.org/rfc/rfc7617
//! [`Routes::layer`]: crate::controller::Routes::layer

use std::{
    fmt,
    sync::Arc,
    task::{Context, Poll},
};

use axum::{
    extract::Request,
    http::{
        header::{AUTHORIZATION, WWW_AUTHENTICATE},
        HeaderValue,
    },
    response::{IntoResponse, Response},
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures_util::future::BoxFuture;
use sha2::{Digest, Sha256};
use tower::{Layer, Service};

use crate::{auth::ct_eq, Error};

const DEFAULT_REALM: &str = "Restricted";

/// Tower layer that protects routes with one HTTP Basic username and password.
///
/// Requests without the configured credentials get `401 Unauthorized` with a
/// `WWW-Authenticate: Basic realm="..."` challenge.
///
/// The `Debug` output never shows the credentials.
#[derive(Clone)]
pub struct BasicAuth {
    inner: Arc<Credentials>,
}

struct Credentials {
    // Digests, so the comparison takes the same time whatever the lengths.
    username: [u8; 32],
    password: [u8; 32],
    challenge: HeaderValue,
}

impl BasicAuth {
    /// Accepts only requests that send `username` and `password`.
    ///
    /// The realm is `"Restricted"` until [`BasicAuth::realm`] changes it.
    ///
    /// # Panics
    ///
    /// When `username` contains `:`, which Basic credentials cannot carry.
    #[must_use]
    pub fn new(username: impl AsRef<str>, password: impl AsRef<str>) -> Self {
        let username = username.as_ref();
        assert!(
            !username.contains(':'),
            "BasicAuth: the username cannot contain ':'"
        );
        Self {
            inner: Arc::new(Credentials {
                username: digest(username.as_bytes()),
                password: digest(password.as_ref().as_bytes()),
                challenge: challenge(DEFAULT_REALM),
            }),
        }
    }

    /// Sets the realm sent in the `WWW-Authenticate` challenge.
    ///
    /// # Panics
    ///
    /// When `realm` contains `"`, `\` or a character not allowed in a header.
    #[must_use]
    pub fn realm(self, realm: &str) -> Self {
        let Credentials {
            username, password, ..
        } = *self.inner;
        Self {
            inner: Arc::new(Credentials {
                username,
                password,
                challenge: challenge(realm),
            }),
        }
    }

    fn accepts(&self, request: &Request) -> bool {
        let Some((username, password)) = request
            .headers()
            .get(AUTHORIZATION)
            .and_then(|value| decode(value.as_bytes()))
        else {
            return false;
        };
        // `&`, not `&&`: a wrong username still pays for the password check.
        ct_eq(digest(&username), self.inner.username)
            & ct_eq(digest(&password), self.inner.password)
    }

    fn unauthorized(&self) -> Response {
        let mut response =
            Error::Unauthorized("basic auth: missing or invalid credentials".to_string())
                .into_response();
        response
            .headers_mut()
            .insert(WWW_AUTHENTICATE, self.inner.challenge.clone());
        response
    }
}

impl fmt::Debug for BasicAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BasicAuth")
            .field("challenge", &self.inner.challenge)
            .finish_non_exhaustive()
    }
}

fn digest(value: &[u8]) -> [u8; 32] {
    Sha256::digest(value).into()
}

fn challenge(realm: &str) -> HeaderValue {
    assert!(
        !realm.contains(['"', '\\']),
        "BasicAuth: the realm cannot contain '\"' or '\\'"
    );
    HeaderValue::from_str(&format!("Basic realm=\"{realm}\""))
        .expect("BasicAuth: the realm must be a valid header value")
}

/// Splits `Basic <base64(user:password)>` into its two halves. The scheme is
/// case-insensitive (RFC 7617 §2); the password may itself contain `:`.
fn decode(header: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let (scheme, token) = header.split_at_checked(6)?;
    if !scheme.eq_ignore_ascii_case(b"basic ") {
        return None;
    }
    let decoded = STANDARD.decode(token.trim_ascii()).ok()?;
    let colon = decoded.iter().position(|&b| b == b':')?;
    Some((decoded[..colon].to_vec(), decoded[colon + 1..].to_vec()))
}

impl<S> Layer<S> for BasicAuth {
    type Service = BasicAuthService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        BasicAuthService {
            auth: self.clone(),
            inner,
        }
    }
}

/// The service [`BasicAuth`] wraps around each route.
#[derive(Clone, Debug)]
pub struct BasicAuthService<S> {
    auth: BasicAuth,
    inner: S,
}

impl<S> Service<Request> for BasicAuthService<S>
where
    S: Service<Request, Response = Response> + Send + 'static,
    S::Future: Send + 'static,
{
    type Response = Response;
    type Error = S::Error;
    type Future = BoxFuture<'static, Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request) -> Self::Future {
        if self.auth.accepts(&request) {
            Box::pin(self.inner.call(request))
        } else {
            let response = self.auth.unauthorized();
            Box::pin(async move { Ok(response) })
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::StatusCode, routing::get, Router};
    use tower::ServiceExt;

    use super::*;
    use crate::{app::AppContext, controller::Routes, tests_cfg};

    fn header(user_pass: &str) -> String {
        format!("Basic {}", STANDARD.encode(user_pass))
    }

    async fn app(auth: BasicAuth) -> Router {
        let ctx = tests_cfg::app::get_app_context().await;
        let protected = Routes::new()
            .add("/secret", get(|| async { "secret" }))
            .layer(auth)
            .add("/open", get(|| async { "open" }));
        let mut router = Router::<AppContext>::new();
        for handler in protected.handlers {
            router = router.route(&handler.uri, handler.method);
        }
        router.with_state(ctx)
    }

    async fn send(auth: BasicAuth, path: &str, authorization: Option<&str>) -> Response {
        let mut request = Request::builder().uri(path);
        if let Some(value) = authorization {
            request = request.header(AUTHORIZATION, value);
        }
        app(auth)
            .await
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    fn auth() -> BasicAuth {
        BasicAuth::new("admin", "pa:ss")
    }

    #[tokio::test]
    async fn accepts_the_right_credentials() {
        let response = send(auth(), "/secret", Some(&header("admin:pa:ss"))).await;
        assert_eq!(response.status(), StatusCode::OK);
        let response = send(
            auth(),
            "/secret",
            Some(&format!("bAsIc {}", STANDARD.encode("admin:pa:ss"))),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn rejects_anything_else_with_a_challenge() {
        let bad = [
            None,
            Some("Bearer abc".to_string()),
            Some("Basic".to_string()),
            Some("Basic !!not-base64!!".to_string()),
            Some(header("admin")),
            Some(header("admin:wrong")),
            Some(header("root:pa:ss")),
            Some(header("admin:pa:ss ")),
            Some(header(":")),
        ];
        for authorization in bad {
            let response = send(auth(), "/secret", authorization.as_deref()).await;
            assert_eq!(
                response.status(),
                StatusCode::UNAUTHORIZED,
                "{authorization:?}"
            );
            assert_eq!(
                response.headers()[WWW_AUTHENTICATE],
                "Basic realm=\"Restricted\""
            );
        }
    }

    #[tokio::test]
    async fn sends_a_custom_realm() {
        let response = send(auth().realm("Admin area"), "/secret", None).await;
        assert_eq!(
            response.headers()[WWW_AUTHENTICATE],
            "Basic realm=\"Admin area\""
        );
    }

    #[tokio::test]
    async fn leaves_routes_added_after_the_layer_open() {
        let response = send(auth(), "/open", None).await;
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[test]
    #[should_panic(expected = "username cannot contain ':'")]
    fn refuses_a_colon_in_the_username() {
        let _ = BasicAuth::new("ad:min", "x");
    }

    #[test]
    #[should_panic(expected = "realm cannot contain")]
    fn refuses_a_quote_in_the_realm() {
        let _ = auth().realm("a\"b");
    }

    #[test]
    fn debug_hides_the_credentials() {
        let debug = format!("{:?}", BasicAuth::new("admin", "hunter2"));
        assert!(
            !debug.contains("admin") && !debug.contains("hunter2"),
            "{debug}"
        );
    }
}
