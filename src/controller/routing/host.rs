//! The subdomain a request is for, as Rails' `request.subdomain` reads it.

use std::net::IpAddr;

use axum::http::{header::HOST, request::Parts, uri::Authority};

/// The subdomain of the host a request is for: `admin` for `admin.example.com`.
///
/// It is `a.b` for `a.b.example.com:3000`, and empty for `example.com` or an
/// IP address. The host is the last entry of
/// `X-Forwarded-Host`, or else `Host`.
///
/// `tld_length` is the number of dots in the part of the domain anyone can
/// register under: `1` for `example.com`, `2` for `example.co.uk`, `0` for
/// `localhost`. [`Route::subdomain`](super::Route::subdomain) uses `1`; for
/// another, use this in a `constraint_fn`:
///
/// ```rust
/// use loco_rs::controller::{routing::subdomain, RouteSet};
///
/// # async fn stats() -> &'static str { "" }
/// # let mut routes = RouteSet::new();
/// routes
///     .get("/stats", stats)
///     .constraint_fn(|parts| subdomain(parts, 2) == "admin");
/// ```
#[must_use]
pub fn subdomain(parts: &Parts, tld_length: usize) -> String {
    let forwarded = parts
        .headers
        .get_all("x-forwarded-host")
        .iter()
        .next_back()
        .and_then(|value| value.to_str().ok()?.rsplit(',').next())
        .map(str::trim)
        .filter(|host| !host.is_empty());
    let authority = forwarded
        .or_else(|| parts.headers.get(HOST)?.to_str().ok())
        // HTTP/2 sends the host in the URI (`:authority`).
        .or_else(|| parts.uri.authority().map(Authority::as_str))
        .unwrap_or_default();
    // An IPv6 address, the one host with a colon of its own.
    if authority.starts_with('[') {
        return String::new();
    }
    let host = authority.split(':').next().unwrap_or_default();
    let host = host.strip_suffix('.').unwrap_or(host);
    if host.parse::<IpAddr>().is_ok() {
        return String::new();
    }
    let labels: Vec<_> = host.split('.').collect();
    let end = labels.len().saturating_sub(tld_length.saturating_add(1));
    labels[..end].join(".").to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use axum::http::Request;

    use super::*;

    fn of(uri: &str, headers: &[(&str, &str)], tld_length: usize) -> String {
        let mut request = Request::builder().uri(uri);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        subdomain(&request.body(()).unwrap().into_parts().0, tld_length)
    }

    #[test]
    fn reads_the_host_as_rails_does() {
        for (host, tld_length, expected) in [
            ("admin.example.com", 1, "admin"),
            ("Admin.Example.com:3000", 1, "admin"),
            ("admin.example.com.", 1, "admin"),
            ("a.b.example.com", 1, "a.b"),
            ("example.com", 1, ""),
            ("localhost:5150", 1, ""),
            ("admin.localhost:5150", 0, "admin"),
            ("admin.example.co.uk", 2, "admin"),
            ("admin.example.com", usize::MAX, ""),
            ("192.168.1.10:3000", 1, ""),
            ("[::1]:3000", 1, ""),
            ("", 1, ""),
        ] {
            assert_eq!(of("/", &[("host", host)], tld_length), expected, "{host}");
        }
    }

    #[test]
    fn the_nearest_proxys_host_wins() {
        let host = ("host", "app.example.com");
        for (forwarded, expected) in [
            ("evil.example.com, admin.example.com", "admin"),
            ("", "app"),
        ] {
            let headers = [host, ("x-forwarded-host", forwarded)];
            assert_eq!(of("/", &headers, 1), expected);
        }
        assert_eq!(of("http://admin.example.com/", &[], 1), "admin");
    }
}
