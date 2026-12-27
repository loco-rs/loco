use std::{num::NonZeroUsize, time::Duration};

use serde::{Deserialize, Serialize};

use crate::controller::middleware;

/// Server configuration structure.
///
/// Example (development):
/// ```yaml
/// # config/development.yaml
/// server:
///   port: <%= get_env(name="NODE_PORT", default=5150) %>
///   host: http://localhost
///   middlewares:
///     limit_payload:
///       body_limit: 5mb
///     logger:
///       enable: true
///     catch_panic:
///       enable: true
///     timeout_request:
///       enable: true
///       timeout: 5000
///     compression:
///       enable: true
///     cors:
///       enable: true
///       allow_origins: ["https://example.com"]
/// ```
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Server {
    /// The address on which the server should listen on for incoming
    /// connections.
    #[serde(default = "default_binding")]
    pub binding: String,
    /// The port on which the server should listen for incoming connections.
    pub port: i32,
    /// The public URL of the app, as Rails' `default_url_options`:
    /// `https://example.com`, with its scheme. Mail links and `url_for` start
    /// with it; see [`full_url`](Self::full_url).
    pub host: String,
    /// Identify via the `X-Powered-By` header
    pub ident: Option<String>,
    /// The hosts the app answers for, Rails' `config.hosts`: `example.com`,
    /// `.example.com` for its subdomains too, `10.0.0.0/8`, or `*`. Another
    /// host gets `403`. Without a list, production answers for the host in
    /// [`host`](Self::host), and development for that one, local names and IP
    /// addresses. Production does not start with an empty list; `*`
    /// is the way to accept any host.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
    /// The `Content-Security-Policy` header. None is sent without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csp: Option<middleware::content_security_policy::ContentSecurityPolicy>,
    /// How long the server waits for a client; see [`Timeouts`].
    #[serde(default)]
    pub timeouts: Timeouts,
    /// The most connections open at once, websockets included. One more waits
    /// until another closes. Without it, or with `0`, the operating system's
    /// limit on open files is the only one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_connections: Option<usize>,
    /// The largest `page_size` a request can ask for through
    /// [`PaginationQuery`](crate::controller::views::pagination::PaginationQuery).
    /// A larger one is lowered to this. One endpoint can allow more with
    /// [`PaginationUpTo`](crate::controller::views::pagination::PaginationUpTo).
    /// `0` allows any size. Default 100.
    #[serde(default = "default_max_page_size")]
    pub max_page_size: u64,
    /// Middleware configurations for the server, including payload limits,
    /// logging, and error handling.
    #[serde(default)]
    pub middlewares: middleware::Config,
}

/// How long the server waits for a client before it closes the connection, in
/// milliseconds. `0` turns a limit off. The defaults are Puma's, except
/// `write`.
///
/// None of them limits how long the app takes to answer: that is the
/// `timeout_request` middleware.
///
/// ```yaml
/// server:
///   timeouts:
///     headers: 30000
///     body: 30000
///     idle: 65000
///     write: 60000
/// ```
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Timeouts {
    /// For the complete headers of a request, from its first byte or from the
    /// opening of the connection. Default 30000.
    pub headers: u64,
    /// For the next piece of a request body. It starts again with every
    /// piece, so a slow upload that makes progress is not cut off. Default
    /// 30000.
    pub body: u64,
    /// For the next request on a connection that is kept open. Set it higher
    /// than the idle time of a load balancer in front of the app. Default
    /// 65000.
    pub idle: u64,
    /// For the client to take more of a response. It starts again whenever
    /// the client takes some. Default 60000.
    pub write: u64,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            headers: 30_000,
            body: 30_000,
            idle: 65_000,
            write: 60_000,
        }
    }
}

impl Timeouts {
    pub(crate) fn headers(&self) -> Option<Duration> {
        limit(self.headers)
    }

    pub(crate) fn body(&self) -> Option<Duration> {
        limit(self.body)
    }

    pub(crate) fn idle(&self) -> Option<Duration> {
        limit(self.idle)
    }

    pub(crate) fn write(&self) -> Option<Duration> {
        limit(self.write)
    }
}

fn limit(ms: u64) -> Option<Duration> {
    (ms > 0).then(|| Duration::from_millis(ms))
}

fn default_binding() -> String {
    "localhost".to_string()
}

const fn default_max_page_size() -> u64 {
    Server::DEFAULT_MAX_PAGE_SIZE
}

impl Server {
    /// What is wrong with a [`host`](Self::host) that names no scheme, which
    /// boot logs as a warning.
    pub(crate) fn host_warning(&self) -> Option<String> {
        let host = &self.host;
        (!host.contains("://")).then(|| {
            format!(
                "server.host is `{host}`, without a scheme, so links in mails and from `url_for` \
                 do not work. Set it to the address people open, such as `https://{host}`"
            )
        })
    }

    /// The URL links to the app start with: [`host`](Self::host) as
    /// configured, so an app behind a proxy links to the proxy, not to the
    /// port it listens on.
    ///
    /// The one addition: a plain-HTTP loopback host that names no port
    /// (`http://localhost`, the development default) gets
    /// [`port`](Self::port), which is where such an app is reached.
    #[must_use]
    pub fn full_url(&self) -> String {
        let host = self.host.trim_end_matches('/');
        let (scheme, rest) = host
            .split_once("://")
            .map_or((None, host), |(scheme, rest)| (Some(scheme), rest));
        let authority = rest.split('/').next().unwrap_or_default();
        // An IPv6 address is bracketed; its colons are not a port.
        let (name, has_port) = authority.split_once(']').map_or_else(
            || {
                authority
                    .split_once(':')
                    .map_or((authority, false), |(name, _)| (name, true))
            },
            |(address, after)| (address.trim_start_matches('['), after.starts_with(':')),
        );
        let loopback = name.eq_ignore_ascii_case("localhost")
            || name
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified());
        if has_port || !loopback || scheme.is_some_and(|s| s.eq_ignore_ascii_case("https")) {
            return host.to_string();
        }
        let end = host.len() - rest.len() + authority.len();
        format!("{}:{}{}", &host[..end], self.port, &host[end..])
    }

    /// The default of [`max_page_size`](Self::max_page_size).
    pub(crate) const DEFAULT_MAX_PAGE_SIZE: u64 = 100;
}

/// Background worker configuration
/// Example (development):
/// ```yaml
/// # config/development.yaml
/// workers:
///   mode: BackgroundQueue
/// ```
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Workers {
    /// Toggle between different worker modes
    pub mode: WorkerMode,
    /// With [`BackgroundAsync`](WorkerMode::BackgroundAsync), how many jobs run
    /// at once in one process; the others wait their turn, in the order they
    /// were queued. The default is five for each processor. The other modes do
    /// not read it: a queue has its own `num_workers`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrent_jobs: Option<NonZeroUsize>,
}

impl Workers {
    /// Rails' async adapter runs one job per processor. A job here holds no
    /// thread while it waits for a mail server or the database, which is what
    /// most jobs do most of the time, and with one processor a single slow
    /// answer would hold up all the others.
    const JOBS_PER_PROCESSOR: usize = 5;

    /// [`max_concurrent_jobs`](Self::max_concurrent_jobs), or its default.
    pub(crate) fn job_limit(&self) -> usize {
        self.max_concurrent_jobs.map_or_else(
            || {
                let processors = std::thread::available_parallelism();
                processors.map_or(1, NonZeroUsize::get) * Self::JOBS_PER_PROCESSOR
            },
            NonZeroUsize::get,
        )
    }
}

/// Worker mode configuration
#[derive(Clone, Default, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum WorkerMode {
    /// Workers operate asynchronously in the background, processing queued
    /// tasks. Requires a configured queue backend (Redis, Postgres, or `SQLite`).
    #[default]
    BackgroundQueue,
    /// Workers operate in the foreground in the same process and block until
    /// tasks are completed.
    ForegroundBlocking,
    /// Workers operate asynchronously in the background, processing tasks with
    /// async capabilities in the same process.
    BackgroundAsync,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(host: &str) -> String {
        server(host).full_url()
    }

    fn server(host: &str) -> Server {
        Server {
            binding: default_binding(),
            port: 5150,
            host: host.to_string(),
            ident: None,
            hosts: None,
            csp: None,
            timeouts: Timeouts::default(),
            max_connections: None,
            max_page_size: default_max_page_size(),
            middlewares: middleware::Config::default(),
        }
    }

    #[test]
    fn the_jobs_of_one_process_are_limited() {
        let workers = |yaml: &str| serde_yaml::from_str::<Workers>(yaml);

        let set = workers("{ mode: BackgroundAsync, max_concurrent_jobs: 3 }").unwrap();
        assert_eq!(set.job_limit(), 3);

        let processors = std::thread::available_parallelism().unwrap().get();
        let default = workers("mode: BackgroundAsync").unwrap();
        assert_eq!(default.job_limit(), processors * 5);

        // No job would ever run.
        workers("{ mode: BackgroundAsync, max_concurrent_jobs: 0 }").unwrap_err();
    }

    #[test]
    fn a_host_without_a_scheme_is_warned_about() {
        for host in ["myapp.example.com", "localhost:5150"] {
            let warning = server(host).host_warning().unwrap();
            assert!(warning.contains(&format!("`https://{host}`")), "{warning}");
        }
        for host in ["https://myapp.example.com", "http://localhost"] {
            assert_eq!(server(host).host_warning(), None, "{host}");
        }
    }

    #[test]
    fn a_configured_host_is_the_public_url() {
        for host in [
            "https://example.com",
            "http://example.com",
            "https://example.com:8443",
            "https://example.com/app",
            "example.com",
            "http://10.0.0.5",
            "https://localhost",
        ] {
            assert_eq!(url(host), host);
        }
        assert_eq!(url("https://example.com/"), "https://example.com");
    }

    #[test]
    fn a_local_host_without_a_port_gets_the_listening_one() {
        assert_eq!(url("http://localhost"), "http://localhost:5150");
        assert_eq!(url("http://localhost/"), "http://localhost:5150");
        assert_eq!(url("localhost"), "localhost:5150");
        assert_eq!(url("http://127.0.0.1"), "http://127.0.0.1:5150");
        assert_eq!(url("http://[::1]"), "http://[::1]:5150");
        assert_eq!(url("http://localhost/app"), "http://localhost:5150/app");
        assert_eq!(url("http://localhost:3000"), "http://localhost:3000");
        assert_eq!(url("http://[::1]:3000"), "http://[::1]:3000");
    }

    #[test]
    fn limits_have_defaults_and_refuse_a_wrong_name() {
        let parse = |yaml: &str| {
            serde_yaml::from_str::<Server>(&format!("port: 1\nhost: http://localhost\n{yaml}"))
        };
        let server = parse("").unwrap();
        assert_eq!(server.timeouts, Timeouts::default());
        assert_eq!(server.max_connections, None);
        assert_eq!(server.max_page_size, 100);

        let timeouts = parse("timeouts: {body: 0, idle: 5000}").unwrap().timeouts;
        assert_eq!(timeouts.body(), None);
        assert_eq!(timeouts.idle(), Some(Duration::from_secs(5)));
        assert_eq!(timeouts.headers(), Some(Duration::from_secs(30)));

        assert!(parse("timeouts: {header: 5000}").is_err());
    }
}
