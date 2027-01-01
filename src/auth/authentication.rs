//! Routes that need a signed-in user: Rails 8's `Authentication` concern.
//!
//! [`RequireAuthentication`] is a layer: a signed-out request is answered
//! before the handler runs, with the sign-in page for a browser and `401` for
//! the rest ([`SessionUser::on_signed_out`]). An app protects everything and
//! names what is open, as `allow_unauthenticated_access` does:
//!
//! ```rust,ignore (needs an app)
//! pub fn draw(routes: &mut RouteSet) {
//!     routes.layer(RequireAuthentication);
//!     routes.resources(resources!(controllers::posts));
//!     routes.allow_unauthenticated(|routes| {
//!         routes.resource(resource!(controllers::sessions, only: [new, create]));
//!     });
//! }
//! ```
//!
//! Who is signed in is decided by the app's user model, named once:
//!
//! ```rust,ignore (needs an app)
//! fn authentication() -> Authentication {
//!     Authentication::by::<User>()
//! }
//! ```
//!
//! # Strategies
//!
//! `auth.strategies` lists how a request may say who it is, tried in order;
//! [`CurrentUser`](super::session::CurrentUser) and the layer read the same
//! list. `session` (the default) is the signed session cookie, `jwt` a token
//! at `auth.jwt.location`, `api_key` an `Authorization: Bearer` key.
//!
//! ```yaml
//! auth:
//!   strategies: [session, jwt]
//! ```

use std::{convert::Infallible, fmt, marker::PhantomData, sync::Arc};

use async_trait::async_trait;
use axum::{
    extract::Request,
    http::request::Parts,
    response::{IntoResponse, Response},
};
use futures_util::future::BoxFuture;
use tower::{Layer, Service};

use super::session::{load, SessionUser};
use crate::{app::AppContext, controller::scope, Error};

/// How the app tells who is signed in: its user model.
/// [`Hooks::authentication`](crate::app::Hooks::authentication) returns it.
#[derive(Clone)]
pub struct Authentication(Arc<dyn Authenticator>);

impl fmt::Debug for Authentication {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Authentication")
            .field(&self.0.user_type())
            .finish()
    }
}

impl Default for Authentication {
    /// The id in the session is enough: nothing is loaded. An app with a user
    /// model names it, so a deleted user or a revoked session is signed out.
    fn default() -> Self {
        Self::by::<String>()
    }
}

impl Authentication {
    /// Signed in means that `U` loads.
    #[must_use]
    pub fn by<U: SessionUser>() -> Self {
        Self(Arc::new(By::<U>(PhantomData)))
    }

    /// `Err` holds the answer to a signed-out request.
    ///
    /// The user that was loaded stays with the request, so a `CurrentUser<U>`
    /// in the handler does not load it again.
    pub(crate) async fn check(&self, parts: &mut Parts, ctx: &AppContext) -> Result<(), Response> {
        self.0.check(parts, ctx).await
    }
}

#[async_trait]
trait Authenticator: Send + Sync {
    fn user_type(&self) -> &'static str;
    async fn check(&self, parts: &mut Parts, ctx: &AppContext) -> Result<(), Response>;
}

struct By<U>(PhantomData<fn() -> U>);

#[async_trait]
impl<U: SessionUser> Authenticator for By<U> {
    fn user_type(&self) -> &'static str {
        std::any::type_name::<U>()
    }

    async fn check(&self, parts: &mut Parts, ctx: &AppContext) -> Result<(), Response> {
        match load::<U>(parts, ctx).await {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(U::on_signed_out(ctx, parts).await),
            Err(err) => Err(err.into_response()),
        }
    }
}

/// Answers a signed-out request instead of the routes it is layered on: the
/// sign-in page for a browser, `401` for the rest.
#[derive(Debug, Clone, Copy, Default)]
pub struct RequireAuthentication;

/// Put in a request's extensions, outside [`RequireAuthentication`], it opens
/// the route to everyone (Rails' `allow_unauthenticated_access`).
#[derive(Debug, Clone, Copy, Default)]
pub struct AllowUnauthenticated;

impl<S> Layer<S> for RequireAuthentication {
    type Service = Authenticated<S>;

    fn layer(&self, inner: S) -> Self::Service {
        Authenticated { inner }
    }
}

/// The service of [`RequireAuthentication`].
#[derive(Debug, Clone)]
pub struct Authenticated<S> {
    inner: S,
}

impl<S> Service<Request> for Authenticated<S>
where
    S: Service<Request, Error = Infallible> + Clone + Send + 'static,
    S::Response: IntoResponse,
    S::Future: Send,
{
    type Response = Response;
    type Error = Infallible;
    type Future = BoxFuture<'static, Result<Response, Infallible>>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Infallible>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Request) -> Self::Future {
        // The clone that was polled ready is the one that is called.
        let fresh = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, fresh);
        Box::pin(async move {
            let (mut parts, body) = req.into_parts();
            if parts.extensions.get::<AllowUnauthenticated>().is_none()
                && let Err(refused) = authenticate(&mut parts).await
            {
                return Ok(refused);
            }
            inner
                .call(Request::from_parts(parts, body))
                .await
                .map(IntoResponse::into_response)
        })
    }
}

async fn authenticate(parts: &mut Parts) -> Result<(), Response> {
    let Some(ctx) = scope::context() else {
        // Refuse: without the app there is no telling who this is.
        return Err(Error::Message(
            "`RequireAuthentication` ran outside the app's router".to_string(),
        )
        .into_response());
    };
    let authentication = ctx.shared_store.get::<Authentication>().unwrap_or_default();
    authentication.check(parts, &ctx).await
}

#[cfg(all(test, loco_db))]
mod tests {
    use axum::{
        body::Body,
        http::{header, StatusCode},
    };
    use tower::ServiceExt;

    use super::*;
    use crate::{
        auth::{jwt, session::sign_in_cookies},
        boot,
        config::{AuthStrategy, SessionConfig, JWT},
        controller::RouteSet,
        prelude::{format, CurrentUser},
        tests_cfg::{self, db::AppHook},
        Result,
    };

    const SECRET: &str = "and0LXNlY3JldC1mb3ItdGVzdHM=";

    /// Knows `ann`, by session, token and key.
    #[derive(Clone)]
    struct User(String);

    #[async_trait]
    impl SessionUser for User {
        async fn find_by_session_id(_: &AppContext, id: &str) -> Result<Option<Self>> {
            Ok((id == "ann").then(|| Self(id.to_string())))
        }

        async fn find_by_api_key(_: &AppContext, key: &str) -> Result<Option<Self>> {
            Ok((key == "ann-key").then(|| Self("ann".to_string())))
        }
    }

    async fn whoami(CurrentUser(user): CurrentUser<User>) -> Result<Response> {
        format::text(&user.0)
    }

    async fn open() -> Result<Response> {
        format::text("open")
    }

    async fn ctx(strategies: Option<Vec<AuthStrategy>>) -> AppContext {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.config.auth = Some(crate::config::Auth {
            strategies,
            jwt: Some(JWT {
                location: None,
                secret: SECRET.to_string(),
                expiration: 60,
            }),
            session: Some(SessionConfig {
                sign_in_path: Some("/session/new".to_string()),
                ..SessionConfig::default()
            }),
            oauth: None,
        });
        ctx.shared_store.insert(Authentication::by::<User>());
        ctx
    }

    async fn get(
        ctx: &AppContext,
        path: &str,
        headers: &[(header::HeaderName, String)],
    ) -> Response {
        let mut routes = RouteSet::new();
        // Where it stands among the routes does not matter.
        routes.get("/before", open);
        routes.layer(RequireAuthentication);
        routes.get("/me", whoami);
        routes.get("/closed", open);
        routes.allow_unauthenticated(|routes| {
            routes.get("/open", open);
            routes.get("/shut", open).layer(RequireAuthentication);
            routes.namespace("staff", |staff| {
                staff.layer(RequireAuthentication);
                staff.get("/", open);
                staff.allow_unauthenticated(|staff| {
                    staff.get("/open", open);
                });
            });
        });
        routes.scope("/admin", |admin| {
            admin.layer(RequireAuthentication);
            admin.get("/", open);
            admin.allow_unauthenticated(|admin| {
                admin.get("/open", open);
            });
        });
        let app = boot::build_router::<AppHook>(
            routes.with_framework_routes(&ctx.environment),
            ctx.clone(),
            axum::Router::new(),
        )
        .unwrap();
        let mut req = Request::get(path);
        for (name, value) in headers {
            req = req.header(name, value);
        }
        app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap()
    }

    fn bearer(token: &str) -> Vec<(header::HeaderName, String)> {
        vec![(header::AUTHORIZATION, format!("Bearer {token}"))]
    }

    async fn cookie(ctx: &AppContext, user: &str) -> Vec<(header::HeaderName, String)> {
        sign_in_cookies(ctx, user)
            .await
            .unwrap()
            .iter()
            .map(|c| (header::COOKIE, format!("{}={}", c.name(), c.value())))
            .collect()
    }

    #[tokio::test]
    async fn routes_are_closed_unless_they_are_opened() {
        let ctx = ctx(None).await;
        for path in ["/_ping", "/open", "/admin/open", "/staff/open"] {
            assert_eq!(
                get(&ctx, path, &[]).await.status(),
                StatusCode::OK,
                "{path}"
            );
        }
        for path in ["/before", "/me", "/closed", "/admin", "/shut", "/staff"] {
            let res = get(&ctx, path, &[]).await;
            assert_eq!(res.status(), StatusCode::UNAUTHORIZED, "{path}");
        }

        let res = get(&ctx, "/closed", &[(header::ACCEPT, "text/html".into())]).await;
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            res.headers()[header::LOCATION],
            "/session/new?return_to=/closed"
        );

        let ann = cookie(&ctx, "ann").await;
        for path in ["/me", "/closed", "/admin"] {
            assert_eq!(
                get(&ctx, path, &ann).await.status(),
                StatusCode::OK,
                "{path}"
            );
        }
        // The cookie is genuine, but its user is gone.
        let gone = cookie(&ctx, "bob").await;
        assert_eq!(
            get(&ctx, "/closed", &gone).await.status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[tokio::test]
    async fn the_configured_strategies_are_the_ones_that_work() {
        use AuthStrategy::{ApiKey, Jwt, Session};
        let token = jwt::JWT::new(SECRET)
            .generate_token(60, "ann".to_string(), serde_json::Map::new())
            .unwrap();
        for (strategies, by_cookie, by_token, by_key) in [
            (None, true, false, false),
            (Some(vec![Jwt]), false, true, false),
            (Some(vec![Session, Jwt, ApiKey]), true, true, true),
            (Some(vec![]), false, false, false),
        ] {
            let ctx = ctx(strategies.clone()).await;
            for (headers, works) in [
                (cookie(&ctx, "ann").await, by_cookie),
                (bearer(&token), by_token),
                (bearer("ann-key"), by_key),
                (bearer("wrong"), false),
            ] {
                let status = get(&ctx, "/me", &headers).await.status();
                assert_eq!(
                    status == StatusCode::OK,
                    works,
                    "{strategies:?} {headers:?}"
                );
            }
        }
    }

    /// What a session row or a session record holds is not a credential: it
    /// works only inside the signed cookie or a signed JWT.
    #[tokio::test]
    async fn the_stored_session_value_alone_signs_nobody_in() {
        use AuthStrategy::{ApiKey, Jwt, Session};
        let ctx = ctx(Some(vec![Session, Jwt, ApiKey])).await;
        let signed = cookie(&ctx, "ann").await;
        assert_eq!(get(&ctx, "/me", &signed).await.status(), StatusCode::OK);
        let name = signed[0].1.split_once('=').unwrap().0.to_string();
        for headers in [
            bearer("ann"),
            vec![(header::COOKIE, format!("{name}=ann"))],
            vec![(header::COOKIE, format!("{name}={{\"user_id\":\"ann\"}}"))],
        ] {
            let status = get(&ctx, "/me", &headers).await.status();
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{headers:?}");
        }
    }

    #[tokio::test]
    async fn outside_an_app_everything_is_refused() {
        let app: axum::Router = axum::Router::new()
            .route("/", axum::routing::get(|| async { "ok" }))
            .layer(RequireAuthentication);
        let req = Request::get("/").body(Body::empty()).unwrap();
        let res = app.oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }
}
