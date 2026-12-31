//! The database a request runs on, by its verb: Rails'
//! `ActiveRecord::Middleware::DatabaseSelector`.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::Request,
    http::{header, HeaderMap, HeaderValue},
    middleware::{from_fn, Next},
    response::{IntoResponse, Response},
    Router,
};
use loco_orm::{Base, DatabaseSelector, Registry, ShardKey, Timestamp};

use crate::app::AppContext;

/// The cookie that holds when this browser last wrote, in milliseconds since
/// the epoch (Rails' `session[:last_write]`).
const LAST_WRITE: &str = "loco_last_write";

/// Runs a `GET` or `HEAD` request on the read replica (`database.replica_uri`)
/// and refuses its writes; any other request runs on the primary.
///
/// For `delay` after a write, the browser that made it reads from the primary,
/// as the replica may not have the write yet. It remembers the time in a
/// cookie. Rails: `config.active_record.database_selector = { delay: 2.seconds }`.
///
/// It decides for the statements that name no database. `.on(&ctx.db)` still
/// runs on the primary, and so does a body that is streamed after the handler
/// has returned.
///
/// ```rust,ignore (needs an app)
/// async fn after_routes(router: AxumRouter, ctx: &AppContext) -> Result<AxumRouter> {
///     Ok(SelectDatabase::new(Duration::from_secs(2)).around(router, ctx))
/// }
/// ```
#[derive(Clone)]
pub struct SelectDatabase {
    delay: Duration,
    reads: Arc<dyn Fn(&Request) -> bool + Send + Sync>,
}

impl SelectDatabase {
    /// Reads go to the replica from `delay` after the last write.
    #[must_use]
    pub fn new(delay: Duration) -> Self {
        Self {
            delay,
            reads: Arc::new(|request| {
                DatabaseSelector::is_reading_method(request.method().as_str())
            }),
        }
    }

    /// Decides otherwise which requests only read (Rails'
    /// `Resolver#reading_request?`).
    #[must_use]
    pub fn reading_when(
        mut self,
        reads: impl Fn(&Request) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.reads = Arc::new(reads);
        self
    }

    /// `router`, with every request to it on the database it selects.
    pub fn around(self, router: Router, ctx: &AppContext) -> Router {
        let base = Base("app");
        let registry = Registry::new().connect(base, ShardKey::DEFAULT, ctx.db.clone());
        let clock = ctx.clock.clone();
        router.layer(from_fn(move |request: Request, next: Next| {
            let (this, registry, clock) = (self.clone(), registry.clone(), clock.clone());
            async move {
                let reading = (this.reads)(&request);
                let mut session = DatabaseSelector::new(this.delay);
                if let Some(at) = last_write(request.headers()) {
                    session = session.after_write(at);
                }
                let database = match registry.route(base, &session.scope(clock.now(), reading)) {
                    Ok(database) => database,
                    Err(error) => return crate::Error::from(error).into_response(),
                };
                let mut response = database.scope(next.run(request)).await;
                if !reading {
                    remember(&mut response, clock.now(), this.delay);
                }
                response
            }
        }))
    }
}

fn last_write(headers: &HeaderMap) -> Option<Timestamp> {
    let cookies = headers.get_all(header::COOKIE).iter();
    cookies
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == LAST_WRITE)
        .and_then(|(_, at)| Timestamp::from_timestamp_millis(at.parse().ok()?))
}

/// The browser drops the cookie when `delay` is over: from then on it says nothing.
fn remember(response: &mut Response, now: Timestamp, delay: Duration) {
    let (at, age) = (now.timestamp_millis(), delay.as_millis().div_ceil(1000));
    let cookie = format!("{LAST_WRITE}={at}; Path=/; Max-Age={age}; HttpOnly; SameSite=Lax");
    if let Ok(cookie) = HeaderValue::from_str(&cookie) {
        response.headers_mut().append(header::SET_COOKIE, cookie);
    }
}

#[cfg(all(test, feature = "sqlite"))]
mod tests {
    use axum::{
        body::Body,
        http::{Method, StatusCode},
        routing::any,
    };
    use loco_orm::{raw, ConnectOptions, Db};
    use tower::ServiceExt as _;

    use super::*;

    /// An app whose primary and replica are two databases, each with a name in it.
    async fn app(selector: SelectDatabase) -> (Router, AppContext) {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        let options = ConnectOptions::new("sqlite::memory:").replica_url("sqlite::memory:");
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        for sql in [
            "CREATE TABLE whoami (name text)",
            "INSERT INTO whoami VALUES ('primary')",
        ] {
            raw::execute(sql).run().on(&db).await.unwrap();
        }
        ctx.db = db;
        let read = || async {
            // The replica is an empty database: it has no such table.
            let name = raw::query::<(String,)>("SELECT name FROM whoami")
                .first()
                .await;
            name.map_or_else(|_| "replica".to_owned(), |row| row.unwrap().0)
        };
        let write = || async {
            let written = raw::execute("INSERT INTO whoami VALUES ('x')").run().await;
            match written {
                Ok(_) => (StatusCode::OK, String::new()),
                Err(e) => (StatusCode::CONFLICT, e.to_string()),
            }
        };
        let router = Router::new()
            .route("/read", any(read))
            .route("/write", any(write));
        let router = crate::controller::scope_requests(selector.around(router, &ctx), &ctx);
        (router, ctx)
    }

    async fn call(
        app: &Router,
        method: Method,
        path: &str,
        cookie: &str,
    ) -> (StatusCode, String, Option<String>) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("cookie", cookie);
        let response = app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let set = response
            .headers()
            .get("set-cookie")
            .map(|c| c.to_str().unwrap().to_owned());
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap(), set)
    }

    #[tokio::test]
    async fn the_verb_of_a_request_selects_the_database() {
        let (app, _ctx) = app(SelectDatabase::new(Duration::from_secs(2))).await;
        for method in [Method::GET, Method::HEAD] {
            let (_, body, set) = call(&app, method.clone(), "/read", "").await;
            assert!(body == "replica" || method == Method::HEAD);
            assert_eq!(set, None);
        }
        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            let (_, body, set) = call(&app, method, "/read", "").await;
            assert_eq!(body, "primary");
            assert!(set.unwrap().starts_with("loco_last_write="));
        }
        let (status, body, _) = call(&app, Method::GET, "/write", "").await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        let (status, body, _) = call(&app, Method::POST, "/write", "").await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    #[tokio::test]
    async fn a_browser_reads_its_own_write() {
        let (app, _ctx) = app(SelectDatabase::new(Duration::from_secs(3600))).await;
        let (_, _, set) = call(&app, Method::POST, "/write", "").await;
        let cookie = set.unwrap();
        let cookie = format!("a=b; {}", cookie.split(';').next().unwrap());
        let (_, body, set) = call(&app, Method::GET, "/read", &cookie).await;
        assert_eq!((body.as_str(), set), ("primary", None));
        // It is a read all the same, and writes nothing.
        let (status, body, _) = call(&app, Method::GET, "/write", &cookie).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        for old in ["loco_last_write=1000", "loco_last_write=soon"] {
            let (_, body, _) = call(&app, Method::GET, "/read", old).await;
            assert_eq!(body, "replica");
        }
    }

    #[tokio::test]
    async fn the_app_can_say_which_requests_read() {
        let selector = SelectDatabase::new(Duration::from_secs(2))
            .reading_when(|request| request.uri().path() == "/read");
        let (app, _ctx) = app(selector).await;
        let (_, body, _) = call(&app, Method::POST, "/read", "").await;
        assert_eq!(body, "replica");
        let (status, body, _) = call(&app, Method::GET, "/write", "").await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}
