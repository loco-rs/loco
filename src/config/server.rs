use serde::{Deserialize, Serialize};

use crate::controller::middleware;

/// Server configuration structure.
///
/// Example (development):
/// ```yaml
/// # config/development.yaml
/// server:
///   port: {{ get_env(name="NODE_PORT", default=5150) }}
///   host: http://localhost
///   middlewares:
///     limit_payload:
///       enable: true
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
    /// Identify via the `Server` header
    pub ident: Option<String>,
    /// The hosts the app answers for, Rails' `config.hosts`: `example.com`,
    /// `.example.com` for its subdomains too, `10.0.0.0/8`, or `*`. Another
    /// host gets `403`. Without a list, production answers for the host in
    /// [`host`](Self::host); `[]` turns the check off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<Vec<String>>,
    /// The `Content-Security-Policy` header. None is sent without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csp: Option<middleware::content_security_policy::ContentSecurityPolicy>,
    /// Middleware configurations for the server, including payload limits,
    /// logging, and error handling.
    #[serde(default)]
    pub middlewares: middleware::Config,
}

fn default_binding() -> String {
    "localhost".to_string()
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
            middlewares: middleware::Config::default(),
        }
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
}
