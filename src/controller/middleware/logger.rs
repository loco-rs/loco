//! Logger Middleware
//!
//! This middleware provides logging functionality for HTTP requests. It uses
//! `TraceLayer` to log detailed information about each request, such as the
//! HTTP method, URI, version, user agent, and an associated request ID.
//! Additionally, it integrates the application's runtime environment
//! into the log context, allowing environment-specific logging (e.g.,
//! "development", "production").
//!
//! The logged URI hides the values of sensitive parameters, like Rails'
//! `config.filter_parameters`. A query parameter or a route parameter (the
//! `{token}` of `/verify/{token}`) whose name contains one of the configured
//! names, ignoring case, is logged as `[FILTERED]`:
//!
//! ```yaml
//! server:
//!   middlewares:
//!     logger:
//!       enable: true
//!       filter_parameters: [passw, token, code]
//! ```

use std::{fmt, sync::Arc};

use axum::{extract::MatchedPath, http, Router as AXRouter};
use serde::{Deserialize, Serialize};
use tower_http::{add_extension::AddExtensionLayer, trace::TraceLayer};

use crate::{
    app::AppContext,
    controller::middleware::{request_id::LocoRequestId, MiddlewareLayer},
    environment::Environment,
    Result,
};

/// Logged in place of the value of a filtered parameter.
const FILTERED: &str = "[FILTERED]";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    #[serde(default)]
    pub enable: bool,
    /// Parameters whose values are logged as `[FILTERED]`. A query or route
    /// parameter is filtered when its name contains one of these, ignoring
    /// case. Defaults to the list a new Rails app filters.
    #[serde(default = "default_filter_parameters")]
    pub filter_parameters: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enable: false,
            filter_parameters: default_filter_parameters(),
        }
    }
}

fn default_filter_parameters() -> Vec<String> {
    [
        "passw",
        "email",
        "secret",
        "token",
        "_key",
        "crypt",
        "salt",
        "certificate",
        "otp",
        "ssn",
        "cvv",
        "cvc",
    ]
    .map(String::from)
    .to_vec()
}

/// Displays a request URI with the values of filtered parameters hidden.
struct FilteredUri<'a> {
    uri: &'a http::Uri,
    /// The route that matched the request, such as `/verify/{token}`.
    route: Option<&'a str>,
    /// Lowercase parameter names to filter.
    filters: &'a [String],
}

impl FilteredUri<'_> {
    fn is_filtered(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.filters.iter().any(|filter| name.contains(filter))
    }

    /// Whether a route segment such as `{token}` or `{*token}` names a
    /// filtered parameter.
    fn has_filtered_parameter(&self, route_segment: &str) -> bool {
        route_segment
            .split('{')
            .skip(1)
            .filter_map(|rest| rest.split_once('}'))
            .any(|(name, _)| self.is_filtered(name.trim_start_matches('*')))
    }

    fn fmt_path(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.uri.path();
        let Some(route) = self.route else {
            return f.write_str(path);
        };

        let mut route_segments = route.split('/');
        let mut rest = path;
        loop {
            let (segment, tail) = match rest.split_once('/') {
                Some((segment, tail)) => (segment, Some(tail)),
                None => (rest, None),
            };
            let route_segment = route_segments.next().unwrap_or_default();

            // A `{*name}` parameter takes the rest of the path.
            if route_segment.starts_with("{*") {
                return if self.has_filtered_parameter(route_segment) {
                    f.write_str(FILTERED)
                } else {
                    f.write_str(rest)
                };
            }

            if self.has_filtered_parameter(route_segment) {
                f.write_str(FILTERED)?;
            } else {
                f.write_str(segment)?;
            }

            let Some(tail) = tail else {
                return Ok(());
            };
            f.write_str("/")?;
            rest = tail;
        }
    }

    fn fmt_query(&self, query: &str, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, pair) in query.split('&').enumerate() {
            if index > 0 {
                f.write_str("&")?;
            }
            match pair.split_once('=') {
                Some((name, _)) if self.is_filtered_query_name(name) => {
                    write!(f, "{name}={FILTERED}")?;
                }
                _ => f.write_str(pair)?,
            }
        }
        Ok(())
    }

    /// `name` is percent-encoded, as it appears in the query string.
    fn is_filtered_query_name(&self, name: &str) -> bool {
        url::form_urlencoded::parse(name.as_bytes())
            .next()
            .is_some_and(|(name, _)| self.is_filtered(&name))
    }
}

impl fmt::Display for FilteredUri<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.filters.is_empty() {
            return self.uri.fmt(f);
        }
        if let Some(scheme) = self.uri.scheme() {
            write!(f, "{scheme}://")?;
        }
        if let Some(authority) = self.uri.authority() {
            write!(f, "{authority}")?;
        }
        self.fmt_path(f)?;
        if let Some(query) = self.uri.query() {
            f.write_str("?")?;
            self.fmt_query(query, f)?;
        }
        Ok(())
    }
}

/// [`Middleware`] struct responsible for logging HTTP requests.
#[derive(Serialize, Debug)]
pub struct Middleware {
    config: Config,
    environment: Environment,
}

/// Creates a new instance of [`Middleware`] by cloning the [`Config`]
/// configuration.
#[must_use]
pub fn new(config: &Config, environment: &Environment) -> Middleware {
    Middleware {
        config: config.clone(),
        environment: environment.clone(),
    }
}

impl MiddlewareLayer for Middleware {
    /// Returns the name of the middleware
    fn name(&self) -> &'static str {
        "logger"
    }

    /// Returns whether the middleware is enabled or not
    fn is_enabled(&self) -> bool {
        self.config.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    /// Applies the logger middleware to the application router by adding layers
    /// for:
    ///
    /// - `TraceLayer`: Logs detailed information about each HTTP request.
    /// - `AddExtensionLayer`: Adds the current environment to the request
    ///   extensions, making it accessible to the `TraceLayer` for logging.
    ///
    /// The `TraceLayer` is customized with `make_span_with` to extract
    /// request-specific details like method, URI, version, user agent, and
    /// request ID, then create a tracing span for the request. The URI is
    /// logged with the values of `filter_parameters` hidden.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        let filters: Arc<[String]> = self
            .config
            .filter_parameters
            .iter()
            .filter(|name| !name.is_empty())
            .map(|name| name.to_lowercase())
            .collect();

        Ok(app
            .layer(
                TraceLayer::new_for_http().make_span_with(move |request: &http::Request<_>| {
                    let ext = request.extensions();
                    let uri = FilteredUri {
                        uri: request.uri(),
                        route: ext.get::<MatchedPath>().map(MatchedPath::as_str),
                        filters: &filters,
                    };
                    let request_id = ext
                        .get::<LocoRequestId>()
                        .map_or_else(|| "req-id-none".to_string(), |r| r.get().to_string());
                    let user_agent = request
                        .headers()
                        .get(axum::http::header::USER_AGENT)
                        .map_or("", |h| h.to_str().unwrap_or(""));

                    let env: String = request
                        .extensions()
                        .get::<Environment>()
                        .map(std::string::ToString::to_string)
                        .unwrap_or_default();

                    tracing::error_span!(
                        "http-request",
                        "http.method" = tracing::field::display(request.method()),
                        "http.uri" = tracing::field::display(uri),
                        "http.version" = tracing::field::debug(request.version()),
                        "http.user_agent" = tracing::field::display(user_agent),
                        "environment" = tracing::field::display(env),
                        request_id = tracing::field::display(request_id),
                    )
                }),
            )
            .layer(AddExtensionLayer::new(self.environment.clone())))
    }
}

#[cfg(test)]
mod tests {
    use std::{io, sync::Mutex};

    use axum::{body::Body, http::Request, routing::get};
    use tower::ServiceExt;
    use tracing_subscriber::fmt::format::FmtSpan;

    use super::*;
    use crate::tests_cfg;

    /// Collects what the subscriber writes.
    #[derive(Clone, Default)]
    struct Logs(Arc<Mutex<Vec<u8>>>);

    impl io::Write for Logs {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("lock").extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn filtered(uri: &str, route: Option<&str>, filters: &[&str]) -> String {
        let filters: Vec<String> = filters.iter().map(ToString::to_string).collect();
        FilteredUri {
            uri: &uri.parse().expect("uri"),
            route,
            filters: &filters,
        }
        .to_string()
    }

    #[test]
    fn filters_query_parameters_by_name() {
        assert_eq!(
            filtered("/reset?token=abc123&page=2", None, &["token"]),
            "/reset?token=[FILTERED]&page=2"
        );
        assert_eq!(
            filtered(
                "/cb?Reset_Token=abc&user%5Bpassword%5D=hunter2",
                None,
                &["token", "passw"]
            ),
            "/cb?Reset_Token=[FILTERED]&user%5Bpassword%5D=[FILTERED]"
        );
        assert_eq!(
            filtered("/cb?%74oken=abc", None, &["token"]),
            "/cb?%74oken=[FILTERED]"
        );
    }

    #[test]
    fn keeps_query_parameters_that_are_not_filtered() {
        assert_eq!(
            filtered("/search?q=a%20token&flag&=x&", None, &["token"]),
            "/search?q=a%20token&flag&=x&"
        );
    }

    #[test]
    fn filters_route_parameters_by_name() {
        assert_eq!(
            filtered(
                "/api/auth/verify/abc123",
                Some("/api/auth/verify/{token}"),
                &["token"]
            ),
            "/api/auth/verify/[FILTERED]"
        );
        assert_eq!(
            filtered(
                "/users/7/keys/abc123/revoke",
                Some("/users/{id}/keys/{api_key}/revoke"),
                &["_key"]
            ),
            "/users/7/keys/[FILTERED]/revoke"
        );
        assert_eq!(
            filtered("/files/a/b/c", Some("/files/{*secret_path}"), &["secret"]),
            "/files/[FILTERED]"
        );
    }

    #[test]
    fn keeps_route_parameters_that_are_not_filtered() {
        assert_eq!(
            filtered("/posts/42/token", Some("/posts/{id}/token"), &["token"]),
            "/posts/42/token"
        );
        assert_eq!(
            filtered("/files/a/b/c", Some("/files/{*path}"), &["token"]),
            "/files/a/b/c"
        );
        assert_eq!(
            filtered("/verify/abc123", None, &["token"]),
            "/verify/abc123"
        );
    }

    #[test]
    fn keeps_scheme_and_authority() {
        assert_eq!(
            filtered("https://example.com/cb?code=abc&state=xyz", None, &["code"]),
            "https://example.com/cb?code=[FILTERED]&state=xyz"
        );
    }

    #[test]
    fn filters_nothing_without_filter_parameters() {
        assert_eq!(
            filtered("/verify/abc?token=abc", Some("/verify/{token}"), &[]),
            "/verify/abc?token=abc"
        );
    }

    #[test]
    fn config_defaults_to_the_rails_list() {
        let config: Config = serde_json::from_str(r#"{"enable": true}"#).expect("config");

        assert!(config.filter_parameters.contains(&"token".to_string()));
        assert!(config.filter_parameters.contains(&"passw".to_string()));
    }

    #[tokio::test]
    async fn logs_the_filtered_uri() {
        let logs = Logs::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .with_span_events(FmtSpan::NEW)
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);

        let middleware = new(
            &Config {
                enable: true,
                ..Default::default()
            },
            &Environment::Test,
        );
        let app = AXRouter::new().route("/verify/{token}", get(|| async {}));
        let app = middleware
            .apply(app)
            .expect("apply middleware")
            .with_state(tests_cfg::app::get_app_context().await);

        let req = Request::builder()
            .uri("/verify/abc123?email=jane%40example.com&page=2")
            .body(Body::empty())
            .expect("request");
        app.oneshot(req).await.expect("valid response");

        let logs = String::from_utf8(logs.0.lock().expect("lock").clone()).expect("utf8");
        assert!(
            logs.contains("http.uri=/verify/[FILTERED]?email=[FILTERED]&page=2"),
            "logs: {logs}"
        );
        assert!(!logs.contains("abc123"), "logs: {logs}");
    }
}
