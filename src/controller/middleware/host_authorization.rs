//! Refuses requests for a host the app does not serve: Rails' `config.hosts`.
//!
//! A `Host` header is whatever the client sends. An app that builds a link
//! from it, or a browser tricked by DNS rebinding, needs it checked. A host
//! that is not listed gets `403`.
//!
//! ```yaml
//! server:
//!   hosts:
//!     - example.com       # exactly this host, any port
//!     - .example.org      # example.org and every subdomain
//!     - 10.0.0.0/8        # an address range
//! ```
//!
//! In production it is on without a list too, for the host in `server.host`.
//! In development without a list, as in Rails, `localhost`, names under
//! `.localhost` and `.test`, every IP address and the host in `server.host` are
//! allowed. So a site you visit cannot reach the app on your machine through a
//! name of its own. The answer to another host says what to write in the
//! config. Other environments check nothing without a list.
//!
//! `hosts: ["*"]` accepts any host, and logs a warning in production. An empty
//! list does not turn the check off: production does not start with one, nor
//! without a list when `server.host` names no public host. The health checks (`/up`, `/_ping`,
//! `/_health`, `/_readiness`) answer whatever the host is, since a load
//! balancer calls them by address.

use std::net::IpAddr;

use axum::{
    extract::Request,
    http::{header, HeaderName, StatusCode, Uri},
    response::{Html, IntoResponse, Response},
    Router as AXRouter,
};
use serde::Serialize;

use crate::{
    app::AppContext,
    config::Config,
    controller::{
        middleware::{
            error_pages::wants_html,
            steps::{self, Enter, Step},
            MiddlewareLayer,
        },
        monitoring,
    },
    environment::Environment,
    Result,
};

const X_FORWARDED_HOST: HeaderName = HeaderName::from_static("x-forwarded-host");

/// What development allows without a list. `.localhost` is `localhost` too.
const DEVELOPMENT: [&str; 4] = [".localhost", ".test", "0.0.0.0/0", "::/0"];

/// The `host_authorization` middleware.
#[derive(Debug, Clone, Serialize)]
pub struct HostAuthorization {
    hosts: Vec<String>,
    /// The config file to name in the answer; none in production, where the
    /// answer says nothing.
    #[serde(skip)]
    help: Option<String>,
}

impl HostAuthorization {
    /// Allows the hosts in `server.hosts`. Without a list, production allows
    /// the one in `server.host`, development that one and local names and
    /// addresses, and other environments any.
    #[must_use]
    pub fn new(ctx: &AppContext) -> Self {
        let server = &ctx.config.server;
        let production = ctx.environment == Environment::Production;
        let hosts = match &server.hosts {
            Some(hosts) => hosts.clone(),
            None if production => own_host(&server.host).map_or_else(
                // Production does not start like this: see `config::problems`.
                Vec::new,
                |host| vec![host],
            ),
            None if ctx.environment == Environment::Development => {
                let local = DEVELOPMENT.map(ToString::to_string);
                local.into_iter().chain(own_host(&server.host)).collect()
            }
            None => Vec::new(),
        };
        Self {
            hosts,
            help: (!production).then(|| format!("config/{}.yaml", ctx.environment)),
        }
    }

    /// Allows exactly `hosts`, written as in `server.hosts`.
    pub fn allowing<S: Into<String>>(hosts: impl IntoIterator<Item = S>) -> Self {
        Self {
            hosts: hosts.into_iter().map(Into::into).collect(),
            help: None,
        }
    }
}

/// A host the app answers for, for a request that comes from the app itself:
/// the public one when it may, else the first that `server.hosts` names.
#[cfg(all(feature = "console", loco_db))]
pub(crate) fn an_allowed_host(ctx: &AppContext) -> String {
    const LOCAL: &str = "localhost";
    let permissions: Vec<Permission> = HostAuthorization::new(ctx)
        .hosts
        .iter()
        .filter_map(|entry| Permission::parse(entry).ok())
        .collect();
    let own = ctx.config.server.host.parse::<Uri>().ok();
    let own = own
        .as_ref()
        .and_then(|uri| uri.authority().map(axum::http::uri::Authority::as_str));
    if permissions.is_empty() {
        return LOCAL.to_string();
    }
    if let Some(own) = own.filter(|own| allowed(&permissions, own)) {
        return own.to_string();
    }
    permissions
        .iter()
        .find_map(|permission| match permission {
            Permission::Any | Permission::Range(..) => None,
            Permission::Host(name, port) | Permission::Domain(name, port) => {
                Some(port.map_or_else(|| name.clone(), |port| format!("{name}:{port}")))
            }
        })
        .or_else(|| {
            permissions.iter().find_map(|permission| match permission {
                Permission::Range(IpAddr::V6(ip), _) => Some(format!("[{ip}]")),
                Permission::Range(ip, _) => Some(ip.to_string()),
                _ => None,
            })
        })
        .unwrap_or_else(|| LOCAL.to_string())
}

/// Logs that `server.hosts` accepts any host.
pub(crate) fn warn_any_host(config: &Config) {
    let any = |hosts: &Vec<String>| hosts.iter().any(|host| host.trim() == "*");
    if config.server.hosts.as_ref().is_some_and(any) {
        tracing::warn!(
            "every Host header is accepted: `server.hosts` lists `*`. List the app's hosts \
             instead, unless a proxy in front of it checks the header"
        );
    }
}

/// The host in `server.host` (`https://example.com`), unless it is this
/// machine's.
pub(crate) fn own_host(url: &str) -> Option<String> {
    let host = url
        .parse::<Uri>()
        .ok()
        .and_then(|uri| uri.host().map(str::to_ascii_lowercase))?;
    let local = host == "localhost"
        || unbracketed(&host)
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
    (!local).then_some(host)
}

fn unbracketed(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host)
}

/// One entry of `server.hosts`, in lowercase.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Permission {
    Any,
    /// `example.com`, `example.com:8443`.
    Host(String, Option<u16>),
    /// `.example.com`.
    Domain(String, Option<u16>),
    /// `10.0.0.0/8`: the address and how many leading bits count.
    Range(IpAddr, u8),
}

impl Permission {
    fn parse(entry: &str) -> Result<Self> {
        let entry = entry.trim().to_ascii_lowercase();
        let invalid = || {
            crate::Error::Message(format!(
                "server.hosts: `{entry}` is not a host. Use `example.com`, `.example.com` for \
                 its subdomains too, an address or range, or `*`; no scheme and no path"
            ))
        };
        if entry == "*" {
            return Ok(Self::Any);
        }
        if let Ok(ip) = unbracketed(&entry).parse::<IpAddr>() {
            return Ok(Self::Range(ip, bits(&ip)));
        }
        if let Some((ip, prefix)) = entry.split_once('/') {
            let ip = ip.parse::<IpAddr>().map_err(|_| invalid())?;
            let prefix = prefix.parse::<u8>().map_err(|_| invalid())?;
            if prefix > bits(&ip) {
                return Err(invalid());
            }
            return Ok(Self::Range(ip, prefix));
        }
        let (domain, rest) = entry
            .strip_prefix('.')
            .map_or((false, entry.as_str()), |rest| (true, rest));
        let (host, port) = split(rest).ok_or_else(invalid)?;
        if !host.bytes().all(|b| {
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'[' | b']' | b':')
        }) {
            return Err(invalid());
        }
        Ok(if domain {
            Self::Domain(host.to_string(), port)
        } else {
            Self::Host(host.to_string(), port)
        })
    }

    fn allows(&self, host: &str, port: Option<u16>) -> bool {
        let on_port = |wanted: &Option<u16>| wanted.is_none() || *wanted == port;
        match self {
            Self::Any => true,
            Self::Host(name, wanted) => host.eq_ignore_ascii_case(name) && on_port(wanted),
            Self::Domain(name, wanted) => {
                let host = host.as_bytes();
                let subdomain = host
                    .len()
                    .checked_sub(name.len())
                    .map(|at| host.split_at(at))
                    .is_some_and(|(rest, end)| {
                        end.eq_ignore_ascii_case(name.as_bytes())
                            && (rest.is_empty() || rest.ends_with(b"."))
                    });
                subdomain && on_port(wanted)
            }
            Self::Range(range, prefix) => unbracketed(host)
                .parse::<IpAddr>()
                .is_ok_and(|ip| in_range(&ip, range, *prefix)),
        }
    }
}

const fn bits(ip: &IpAddr) -> u8 {
    match ip {
        IpAddr::V4(_) => 32,
        IpAddr::V6(_) => 128,
    }
}

fn in_range(ip: &IpAddr, range: &IpAddr, prefix: u8) -> bool {
    let shift = |len: u8| u32::from(len - prefix);
    match (ip, range) {
        (IpAddr::V4(ip), IpAddr::V4(range)) => {
            (ip.to_bits() ^ range.to_bits())
                .checked_shr(shift(32))
                .unwrap_or(0)
                == 0
        }
        (IpAddr::V6(ip), IpAddr::V6(range)) => {
            (ip.to_bits() ^ range.to_bits())
                .checked_shr(shift(128))
                .unwrap_or(0)
                == 0
        }
        _ => false,
    }
}

/// `example.com:3000` as host and port; `None` when it is neither.
fn split(authority: &str) -> Option<(&str, Option<u16>)> {
    let port_at = match authority.rfind(':') {
        // The colons of `[::1]` are not a port's.
        Some(at) if !authority[at..].contains(']') => Some(at),
        _ => None,
    };
    let (host, port) = match port_at {
        Some(at) => (
            &authority[..at],
            Some(authority[at + 1..].parse::<u16>().ok()?),
        ),
        None => (authority, None),
    };
    // `example.com.` is the same host.
    let host = host.strip_suffix('.').unwrap_or(host);
    (!host.is_empty()).then_some((host, port))
}

fn allowed(permissions: &[Permission], authority: &str) -> bool {
    split(authority).is_some_and(|(host, port)| permissions.iter().any(|p| p.allows(host, port)))
}

impl MiddlewareLayer for HostAuthorization {
    fn name(&self) -> &'static str {
        "host_authorization"
    }

    fn is_enabled(&self) -> bool {
        !self.hosts.is_empty()
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        let permissions = self
            .hosts
            .iter()
            .map(|entry| Permission::parse(entry))
            .collect::<Result<Vec<_>>>()?;
        Ok(Some(Box::new(CheckHost {
            permissions,
            hosts: self.hosts.clone(),
            help: self.help.clone(),
        })))
    }

    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

struct CheckHost {
    permissions: Vec<Permission>,
    /// The permissions as they are written.
    hosts: Vec<String>,
    help: Option<String>,
}

impl Step for CheckHost {
    fn enter(&self, req: &mut Request) -> Enter {
        refused_host(&self.permissions, req).map_or(Enter::Pass, |host| {
            tracing::error!(
                host = %host,
                "blocked host: to allow it, add it to `server.hosts` in config/<env>.yaml"
            );
            let answer = self.help.as_ref().map_or_else(
                || (StatusCode::FORBIDDEN, "Forbidden").into_response(),
                |file| self.explain(&host, file, req),
            );
            Enter::Answer(Box::new(answer))
        })
    }
}

impl CheckHost {
    /// The answer to a developer: which host, from which header, and the line
    /// that allows it.
    fn explain(&self, refused: &str, file: &str, req: &Request) -> Response {
        let in_host = req
            .uri()
            .authority()
            .is_some_and(|authority| authority == refused)
            || req
                .headers()
                .get_all(header::HOST)
                .iter()
                .any(|value| String::from_utf8_lossy(value.as_bytes()).trim() == refused);
        let header = if !in_host && req.headers().contains_key(X_FORWARDED_HOST) {
            "X-Forwarded-Host"
        } else {
            "Host"
        };
        let title = if refused.is_empty() {
            "Blocked: the request names no host".to_string()
        } else {
            format!("Blocked host: {refused}")
        };
        let from = format!(
            "The request's `{header}` header names it, and this app does not answer for it."
        );
        // Only what the setting takes is offered for it.
        let line = split(refused)
            .filter(|_| Permission::parse(refused).is_ok())
            .map(|(host, _)| {
                let hosts = self.hosts.iter().map(String::as_str);
                let name = host.to_ascii_lowercase();
                let listed: Vec<String> = hosts
                    .chain([name.as_str()])
                    .map(|host| serde_json::Value::from(host).to_string())
                    .collect();
                format!("  hosts: [{}]", listed.join(", "))
            });
        let any = "  hosts: [\"*\"]";
        let (write, or) = line.map_or_else(
            || (any.to_string(), None),
            |line| {
                let or = "Or accept any host, for example behind a tunnel whose name changes:";
                (line, Some((or, any)))
            },
        );
        let intro = format!("To allow it, make this the `hosts:` line under `server:` in {file}:");
        let end = "Restart the app after the change.";

        if wants_html(req) {
            let text = |text: &str| text.split('`').map(escape).collect::<String>();
            let mut page = format!(
                "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
                 <title>Blocked host</title>\n</head>\n<body>\n<h1>{}</h1>\n<p>{}</p>\n\
                 <p>{}</p>\n<pre>{}</pre>\n",
                escape(&title),
                text(&from),
                text(&intro),
                escape(&write)
            );
            if let Some((or, any)) = or {
                page += &format!("<p>{}</p>\n<pre>{}</pre>\n", text(or), escape(any));
            }
            page += &format!("<p>{end}</p>\n</body>\n</html>\n");
            return (StatusCode::FORBIDDEN, Html(page)).into_response();
        }
        let mut body = format!("{title}\n{from}\n\n{intro}\n\n{write}\n");
        if let Some((or, any)) = or {
            body += &format!("\n{or}\n\n{any}\n");
        }
        body += &format!("\n{end}\n");
        (StatusCode::FORBIDDEN, body).into_response()
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The host this request may not be served for, if it names one.
fn refused_host(permissions: &[Permission], req: &Request) -> Option<String> {
    if monitoring::PATHS.contains(&req.uri().path()) {
        return None;
    }
    let refused = |host: &str| (!allowed(permissions, host)).then(|| host.to_string());
    // A header sent twice is checked twice: what reads it later may take
    // either one.
    let mut hosts = req.headers().get_all(header::HOST).iter().peekable();
    // HTTP/2 sends the host in the URI (`:authority`), with or without a header.
    let authority = req
        .uri()
        .authority()
        .map(axum::http::uri::Authority::as_str);
    let refused_host = if hosts.peek().is_none() && authority.is_none() {
        refused("")
    } else {
        authority.and_then(refused).or_else(|| {
            hosts.find_map(|value| refused(String::from_utf8_lossy(value.as_bytes()).trim()))
        })
    };
    refused_host.or_else(|| {
        // The nearest proxy's entry, the last one, as Rails reads it.
        let mut forwarded = req.headers().get_all(X_FORWARDED_HOST).iter();
        forwarded.find_map(|list| {
            let list = String::from_utf8_lossy(list.as_bytes());
            let host = list.rsplit(',').next().unwrap_or_default().trim();
            (!host.is_empty()).then(|| refused(host))?
        })
    })
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, routing::get};
    use tower::ServiceExt;

    use super::*;
    use crate::tests_cfg;

    async fn status(hosts: &[&str], headers: &[(&str, &str)], path: &str) -> StatusCode {
        let layer = HostAuthorization::allowing(hosts.iter().copied());
        let ctx = tests_cfg::app::get_app_context().await;
        let app = layer
            .apply(
                AXRouter::new()
                    .route("/", get(|| async { "ok" }))
                    .route("/_ping", get(|| async { "ok" })),
            )
            .unwrap()
            .with_state(ctx);
        let mut req = Request::builder().uri(path);
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        app.oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status()
    }

    #[tokio::test]
    async fn the_log_names_the_setting() {
        use tracing_subscriber::layer::SubscriberExt;
        let tree = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
        let path = tree.root.join("log");
        let file = std::sync::Mutex::new(std::fs::File::create(&path).unwrap());
        let layer = tracing_subscriber::fmt::layer().with_writer(file);
        // With a single subscriber alive, `tracing` lets the thread that first reaches a
        // log line decide whether it is on, and another test may be that thread.
        let _second = tracing::Dispatch::new(tracing_subscriber::registry());
        let guard = tracing::subscriber::set_default(tracing_subscriber::registry().with(layer));
        let refused = status(&["example.com"], &[("host", "evil.net")], "/").await;
        drop(guard);
        assert_eq!(refused, StatusCode::FORBIDDEN);
        let log = std::fs::read_to_string(path).unwrap();
        assert!(log.contains("evil.net"), "{log}");
        assert!(log.contains("server.hosts"), "{log}");
    }

    #[cfg(all(feature = "console", loco_db))]
    #[tokio::test]
    async fn a_host_is_one_the_app_answers_to() {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        for (hosts, host) in [
            (vec!["*", "example.com"], "localhost"),
            (vec!["example.com"], "example.com"),
            (vec![".example.com:8443"], "example.com:8443"),
            (vec!["10.1.0.0/16"], "10.1.0.0"),
            (vec!["*"], "localhost"),
        ] {
            let mut config = ctx.config.clone();
            config.server.hosts = Some(hosts.iter().map(ToString::to_string).collect());
            ctx.config = config;
            assert_eq!(an_allowed_host(&ctx), host);
            let permissions: Vec<_> = hosts
                .iter()
                .map(|entry| Permission::parse(entry).expect("a host"))
                .collect();
            assert!(allowed(&permissions, host), "{host}");
        }
    }

    #[test]
    fn entries_match_hosts() {
        for (entry, yes, no) in [
            (
                "example.com",
                vec!["example.com", "EXAMPLE.com:3000", "example.com."],
                vec![
                    "www.example.com",
                    "example.com.evil.net",
                    "",
                    ":80",
                    "example.com:x",
                ],
            ),
            (
                ".example.com",
                vec!["example.com", "a.b.example.com:1"],
                vec!["badexample.com", "example.com.evil.net"],
            ),
            (
                "example.com:8443",
                vec!["example.com:8443"],
                vec!["example.com"],
            ),
            ("10.0.0.0/8", vec!["10.1.2.3:80"], vec!["11.0.0.1", "[::1]"]),
            ("0.0.0.0/0", vec!["8.8.8.8"], vec!["example.com"]),
            ("::1", vec!["[::1]:3000", "[::1]"], vec!["[::2]"]),
            ("*", vec!["anything"], vec![""]),
        ] {
            let permissions = [Permission::parse(entry).unwrap()];
            for host in yes {
                assert!(allowed(&permissions, host), "{entry} allows {host}");
            }
            for host in no {
                assert!(!allowed(&permissions, host), "{entry} refuses {host}");
            }
        }
    }

    #[test]
    fn an_allowed_host_is_checked_without_a_copy() {
        let permissions = [".example.org", "example.com"].map(|p| Permission::parse(p).unwrap());
        let mut req = Request::new(Body::empty());
        for (name, value) in [
            ("host", "Example.com:3000"),
            ("x-forwarded-host", "a.net, www.Example.org"),
        ] {
            req.headers_mut().insert(name, value.parse().unwrap());
        }
        let counted = allocation_counter::measure(|| {
            assert_eq!(refused_host(&permissions, &req), None);
        });
        assert_eq!(counted.count_total, 0);
        req.headers_mut()
            .insert("x-forwarded-host", "Evil.net".parse().unwrap());
        assert_eq!(
            refused_host(&permissions, &req).as_deref(),
            Some("Evil.net")
        );
    }

    #[test]
    fn a_url_is_not_a_host() {
        for entry in ["https://example.com", "example.com/path", "", "10.0.0.0/40"] {
            assert!(Permission::parse(entry).is_err(), "{entry}");
        }
    }

    #[tokio::test]
    async fn an_unlisted_host_is_refused() {
        let hosts = ["example.com"];
        let ok = |headers| status(&hosts, headers, "/");
        assert_eq!(ok(&[("host", "example.com")]).await, StatusCode::OK);
        assert_eq!(ok(&[("host", "evil.net")]).await, StatusCode::FORBIDDEN);
        assert_eq!(ok(&[]).await, StatusCode::FORBIDDEN);
        assert_eq!(
            ok(&[("host", "example.com"), ("x-forwarded-host", "evil.net")]).await,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            ok(&[
                ("host", "example.com"),
                ("x-forwarded-host", "evil.net, example.com")
            ])
            .await,
            StatusCode::OK
        );
        for second in ["host", "x-forwarded-host"] {
            for (first, then) in [("example.com", "evil.net"), ("evil.net", "example.com")] {
                let headers = [("host", "example.com"), (second, first), (second, then)];
                let status = status(&hosts, &headers, "/").await;
                assert_eq!(status, StatusCode::FORBIDDEN, "{headers:?}");
            }
        }
        assert_eq!(status(&hosts, &[], "/_ping").await, StatusCode::OK);
        // HTTP/2 can name a host in both places.
        for (authority, host) in [("evil.net", "example.com"), ("example.com", "evil.net")] {
            let uri = format!("http://{authority}/");
            let status = status(&hosts, &[("host", host)], &uri).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{authority} {host}");
        }
        assert_eq!(
            status(&hosts, &[("host", "example.com")], "http://example.com/").await,
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn production_serves_its_own_host() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.environment = Environment::Test;
        ctx.config.server.hosts = None;
        assert!(!HostAuthorization::new(&ctx).is_enabled());

        ctx.environment = Environment::Production;
        let mut config = ctx.config.clone();
        for (host, hosts, want) in [
            ("https://app.example.com", None, vec!["app.example.com"]),
            ("http://localhost", None, vec![]),
            ("https://a.example.com", Some(vec![]), vec![]),
            (
                "https://a.example.com",
                Some(vec!["b.example.com".to_string()]),
                vec!["b.example.com"],
            ),
        ] {
            config.server.host = host.to_string();
            config.server.hosts = hosts;
            ctx.config = config.clone();
            assert_eq!(HostAuthorization::new(&ctx).hosts, want, "{host}");
        }
    }

    async fn answer(
        environment: Environment,
        host: &str,
        hosts: Option<&[&str]>,
        headers: &[(&str, &str)],
    ) -> (StatusCode, String, String) {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.environment = environment;
        let mut config = ctx.config.clone();
        config.server.host = host.to_string();
        config.server.hosts = hosts.map(|h| h.iter().map(ToString::to_string).collect());
        ctx.config = config;
        let layer = HostAuthorization::new(&ctx);
        let mut app = AXRouter::new().route("/", get(|| async { "ok" }));
        if layer.is_enabled() {
            app = layer.apply(app).unwrap();
        }
        let mut req = Request::builder().uri("/");
        for (name, value) in headers {
            req = req.header(*name, *value);
        }
        let res = app
            .with_state(ctx)
            .oneshot(req.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status();
        let kind = res.headers().get(header::CONTENT_TYPE);
        let kind = kind.map_or(String::new(), |v| v.to_str().unwrap().to_string());
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, kind, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn development_serves_local_names_addresses_and_its_own_host() {
        let status = async |environment, hosts, name| {
            let own = "https://dev.example.com";
            answer(environment, own, hosts, &[("host", name)]).await.0
        };
        for name in [
            "localhost:5150",
            "app.localhost",
            "app.test",
            "127.0.0.1:5150",
            "192.168.1.7",
            "0.0.0.0",
            "[::1]:5150",
            "[2001:db8::1]",
            "dev.example.com",
        ] {
            assert_eq!(
                status(Environment::Development, None, name).await,
                StatusCode::OK,
                "{name}"
            );
        }
        for name in [
            "evil.net",
            "web",
            "localhost.evil.net",
            "127.0.0.1.evil.net",
        ] {
            for (environment, hosts, want) in [
                (Environment::Development, None, StatusCode::FORBIDDEN),
                (Environment::Development, Some(&["*"][..]), StatusCode::OK),
                (Environment::Test, None, StatusCode::OK),
                (Environment::Any("staging".into()), None, StatusCode::OK),
            ] {
                let got = status(environment.clone(), hosts, name).await;
                assert_eq!(got, want, "{name} in {environment}");
            }
        }
        // A list says which hosts there are, also when `localhost` is not one.
        let hosts = Some(&["web"][..]);
        for (name, want) in [
            ("web", StatusCode::OK),
            ("localhost", StatusCode::FORBIDDEN),
        ] {
            assert_eq!(status(Environment::Development, hosts, name).await, want);
        }
    }

    #[tokio::test]
    async fn the_development_page_says_what_to_write() {
        let refused = async |hosts, headers: &[(&str, &str)]| {
            let (status, kind, body) =
                answer(Environment::Development, "http://localhost", hosts, headers).await;
            assert_eq!(status, StatusCode::FORBIDDEN);
            (kind, body)
        };
        let html = ("accept", "text/html");

        // The line keeps what was allowed, and it works.
        let (kind, body) = refused(None, &[("host", "Web:5150")]).await;
        assert!(kind.starts_with("text/plain"), "{kind}");
        for part in ["Web:5150", "config/development.yaml", "Restart"] {
            assert!(body.contains(part), "{part}: {body}");
        }
        let line = body.lines().find(|l| l.contains("hosts: [")).unwrap();
        let yaml: serde_yaml::Value = serde_yaml::from_str(line).unwrap();
        let listed: Vec<String> = serde_yaml::from_value(yaml["hosts"].clone()).unwrap();
        let listed: Vec<&str> = listed.iter().map(String::as_str).collect();
        for name in ["web:5150", "localhost:5150", "127.0.0.1", "[::1]"] {
            let headers = [("host", name)];
            let (status, ..) = answer(Environment::Development, "", Some(&listed), &headers).await;
            assert_eq!(status, StatusCode::OK, "{name}: {line}");
        }

        let (_, body) = refused(Some(&["a.example"]), &[("host", "web"), html]).await;
        assert!(
            body.contains("hosts: [&quot;a.example&quot;, &quot;web&quot;]"),
            "{body}"
        );

        // A tunnel may keep `Host` and name itself in the other header.
        let headers = [
            ("host", "localhost"),
            ("x-forwarded-host", "x.tunnel.dev"),
            html,
        ];
        let (kind, body) = refused(None, &headers).await;
        assert!(kind.starts_with("text/html"), "{kind}");
        assert!(body.contains("X-Forwarded-Host"), "{body}");
        assert!(body.contains("x.tunnel.dev"), "{body}");

        // What is no host cannot be listed, nor does it run.
        for name in ["<script>alert(1)</script>", "a\"]", ""] {
            let (_, body) = refused(None, &[("host", name), html]).await;
            assert!(!body.contains("<script>"), "{body}");
            assert!(!body.contains("hosts: [&quot;.localhost"), "{body}");
        }
    }

    #[test]
    fn accepting_any_host_is_warned_about() {
        #[derive(Clone, Default)]
        struct Log(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Log {
            fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(data);
                Ok(data.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }

        for (hosts, warns) in [
            (vec!["*"], true),
            (vec!["example.com", " * "], true),
            (vec!["example.com"], false),
        ] {
            let log = Log::default();
            let writer = log.clone();
            let subscriber = tracing_subscriber::fmt()
                .with_writer(move || writer.clone())
                .finish();
            let mut config = tests_cfg::config::test_config();
            config.server.hosts = Some(hosts.iter().map(ToString::to_string).collect());
            tracing::subscriber::with_default(subscriber, || warn_any_host(&config));

            let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
            assert_eq!(
                log.contains("WARN") && log.contains("server.hosts"),
                warns,
                "{hosts:?}: {log}"
            );
        }
    }
}
