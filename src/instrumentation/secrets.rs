//! What the request being served sent under filtered names, in its headers,
//! path, query and body, so that [`scrub`](super::scrub) finds the values
//! where no name stands next to them.
//!
//! The request only keeps references to what arrived. Values are read from
//! them when the first text is scrubbed, so a request that logs nothing pays
//! for none of it.

use std::{
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll},
};

use axum::{
    body::{Body, Bytes, HttpBody},
    extract::{MatchedPath, RawPathParams, Request},
    http::{header, HeaderMap, Uri},
    RequestExt as _,
};
use serde_json::Value;

use super::{filter, scrub, State};

/// What is kept of a JSON or form body: axum's own default limit for one.
const MAX_BODY: usize = 2 * 1024 * 1024;
/// What is kept of one multipart text field, and of a part's headers.
const MAX_FIELD: usize = 64 * 1024;
/// A cookie shorter than this is a preference (`theme=dark`), not a secret,
/// unless its name is filtered.
const COOKIE: usize = 16;

/// The secrets of one request.
#[derive(Default)]
pub(super) struct Secrets(Mutex<Sources>);

#[derive(Default)]
struct Sources {
    headers: HeaderMap,
    uri: Uri,
    path: Option<RawPathParams>,
    body: Option<Kept>,
    /// Something arrived since `values` was made.
    stale: bool,
    values: Vec<String>,
}

impl Secrets {
    /// What is known before the request is routed.
    pub(super) fn new(req: &Request) -> Self {
        Self(Mutex::new(Sources {
            headers: req.headers().clone(),
            uri: req.uri().clone(),
            stale: true,
            ..Sources::default()
        }))
    }

    /// `f` on the values, the longest first. Nothing while they are in use:
    /// a panic hook may ask from inside.
    pub(super) fn with(&self, f: impl FnOnce(&[String])) {
        if let Ok(mut sources) = self.0.try_lock() {
            if sources.stale {
                sources.stale = false;
                sources.values = sources.read();
            }
            f(&sources.values);
        }
    }

    fn change(&self, f: impl FnOnce(&mut Sources)) {
        let mut sources = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        f(&mut sources);
        sources.stale = true;
    }

    /// The parameters in the path of the route `req` matched.
    pub(super) async fn keep_path(&self, req: &mut Request) {
        let has_params = req
            .extensions()
            .get::<MatchedPath>()
            .is_none_or(|path| path.as_str().contains('{'));
        if has_params && let Ok(path) = req.extract_parts::<RawPathParams>().await {
            self.change(|sources| sources.path = Some(path));
        }
    }

    /// A body already read.
    pub(super) fn keep_read(&self, headers: &HeaderMap, bytes: &Bytes) {
        if let Some(mut kept) = Kept::of(headers) {
            kept.feed(bytes);
            self.change(|sources| sources.body = Some(kept));
        }
    }
}

/// `req` with a body that is kept as the handler reads it.
pub(super) fn keep_body(req: Request, state: &Arc<State>) -> Request {
    if req.body().is_end_stream() {
        return req;
    }
    let Some(kept) = Kept::of(req.headers()) else {
        return req;
    };
    state.secrets.change(|sources| sources.body = Some(kept));
    let state = state.clone();
    req.map(|body| Body::new(Tee { body, state }))
}

impl Sources {
    fn read(&self) -> Vec<String> {
        let mut found = Vec::new();
        for (name, value) in &self.headers {
            let value = String::from_utf8_lossy(value.as_bytes());
            if *name == header::AUTHORIZATION || *name == header::PROXY_AUTHORIZATION {
                authorization(&value, &mut found);
            } else if *name == header::COOKIE {
                cookies(&value, &mut found);
            } else if filter::is_filtered(&name.as_str().replace('-', "_")) {
                found.push(value.into_owned());
            }
        }
        if let Some(path) = &self.path {
            found.extend(
                path.iter()
                    .filter(|(name, _)| filter::is_filtered(name))
                    .map(|(_, value)| value.to_string()),
            );
        }
        if let Some(query) = self.uri.query() {
            pairs(query.as_bytes(), &mut found);
        }
        match &self.body {
            Some(Kept::Json(bytes)) => {
                if let Ok(value) = serde_json::from_slice::<Value>(bytes) {
                    found.extend(scrub::secrets(&value));
                }
            }
            Some(Kept::Form(bytes)) => pairs(bytes, &mut found),
            Some(Kept::Multipart(parts)) => found.extend(parts.values.iter().cloned()),
            None => {}
        }
        scrub::longest_first(found)
    }
}

fn pairs(encoded: &[u8], found: &mut Vec<String>) {
    found.extend(
        url::form_urlencoded::parse(encoded)
            .filter(|(name, _)| filter::is_filtered(name))
            .map(|(_, value)| value.into_owned()),
    );
}

/// `Bearer <token>` whole and the token alone; for `Basic`, also the password.
fn authorization(value: &str, found: &mut Vec<String>) {
    found.push(value.to_string());
    let Some((scheme, credentials)) = value.split_once(' ') else {
        return;
    };
    let credentials = credentials.trim();
    found.push(credentials.to_string());
    #[cfg(any(loco_db, feature = "auth"))]
    if scheme.eq_ignore_ascii_case("basic") {
        use base64::Engine as _;
        if let Ok(decoded) = base64::engine::general_purpose::STANDARD.decode(credentials)
            && let Ok(decoded) = String::from_utf8(decoded)
        {
            if let Some((_, password)) = decoded.split_once(':') {
                found.push(password.to_string());
            }
            found.push(decoded);
        }
    }
    #[cfg(not(any(loco_db, feature = "auth")))]
    let _ = scheme;
}

fn cookies(value: &str, found: &mut Vec<String>) {
    for (name, value) in value.split(';').filter_map(|pair| pair.split_once('=')) {
        let value = value.trim();
        if value.len() >= COOKIE || filter::is_filtered(name.trim()) {
            found.push(value.to_string());
        }
    }
}

/// What is kept of a body, by its content type.
enum Kept {
    Json(Vec<u8>),
    Form(Vec<u8>),
    Multipart(Parts),
}

impl Kept {
    fn of(headers: &HeaderMap) -> Option<Self> {
        let content_type = headers.get(header::CONTENT_TYPE)?.to_str().ok()?;
        let (mime, parameters) = content_type.split_once(';').unwrap_or((content_type, ""));
        let mime = mime.trim().to_ascii_lowercase();
        if mime == "application/json" || mime.ends_with("+json") {
            Some(Self::Json(Vec::new()))
        } else if mime == "application/x-www-form-urlencoded" {
            Some(Self::Form(Vec::new()))
        } else if mime == "multipart/form-data" {
            parameter(parameters, "boundary").map(|boundary| Self::Multipart(Parts::new(&boundary)))
        } else {
            None
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        match self {
            Self::Json(kept) | Self::Form(kept) => {
                let room = MAX_BODY - kept.len();
                kept.extend_from_slice(&bytes[..bytes.len().min(room)]);
            }
            Self::Multipart(parts) => parts.feed(bytes),
        }
    }
}

/// The value of `name` in `; name="value"; other=value`.
fn parameter(parameters: &str, name: &str) -> Option<String> {
    let mut rest = parameters;
    loop {
        rest = rest.trim_start_matches([';', ' ', '\t']);
        let (key, value) = rest.split_once('=')?;
        let (value, after) = if let Some(quoted) = value.strip_prefix('"') {
            let mut end = None;
            let mut escaped = false;
            for (at, c) in quoted.char_indices() {
                if c == '"' && !escaped {
                    end = Some(at);
                    break;
                }
                escaped = c == '\\' && !escaped;
            }
            let end = end?;
            (quoted[..end].replace("\\\"", "\""), &quoted[end + 1..])
        } else {
            let end = value.find(';').unwrap_or(value.len());
            (value[..end].trim().to_string(), &value[end..])
        };
        if key.trim().eq_ignore_ascii_case(name) {
            return Some(value);
        }
        rest = after;
    }
}

/// Reads a multipart body as it passes and keeps its filtered text fields.
/// Nothing is kept of a file.
struct Parts {
    /// `\r\n--boundary`
    delimiter: Vec<u8>,
    pending: Vec<u8>,
    at: Part,
    values: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Headers,
    /// A field's text, and whether it is kept.
    Content {
        keep: bool,
    },
}

impl Parts {
    fn new(boundary: &str) -> Self {
        Self {
            delimiter: format!("\r\n--{boundary}").into_bytes(),
            // The first delimiter has no line break before it.
            pending: b"\r\n".to_vec(),
            at: Part::Content { keep: false },
            values: Vec::new(),
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.pending.extend_from_slice(bytes);
        let mut from = 0;
        loop {
            let rest = &self.pending[from..];
            match self.at {
                Part::Headers => {
                    let Some(end) = find(rest, b"\r\n\r\n") else {
                        if rest.len() > MAX_FIELD {
                            self.at = Part::Content { keep: false };
                            continue;
                        }
                        break;
                    };
                    let keep = is_secret_field(&String::from_utf8_lossy(&rest[..end]));
                    self.at = Part::Content { keep };
                    // An empty field's delimiter starts right after.
                    from += end + 4;
                }
                Part::Content { keep } => {
                    let Some(end) = find(rest, &self.delimiter) else {
                        if !keep || rest.len() > MAX_FIELD {
                            self.at = Part::Content { keep: false };
                            from += rest.len().saturating_sub(self.delimiter.len() - 1);
                        }
                        break;
                    };
                    if keep && let Ok(text) = std::str::from_utf8(&rest[..end]) {
                        self.values.push(text.to_string());
                    }
                    from += end + self.delimiter.len();
                    self.at = Part::Headers;
                }
            }
        }
        self.pending.drain(..from);
    }
}

fn find(text: &[u8], wanted: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(at) = text[from..].iter().position(|byte| *byte == b'\r') {
        if text[from + at..].starts_with(wanted) {
            return Some(from + at);
        }
        from += at + 1;
    }
    None
}

/// Whether a part's headers name a filtered text field.
fn is_secret_field(headers: &str) -> bool {
    headers.lines().any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            let (_, parameters) = value.split_once(';').unwrap_or_default();
            name.trim().eq_ignore_ascii_case("content-disposition")
                && parameter(parameters, "filename").is_none()
                && parameter(parameters, "filename*").is_none()
                && parameter(parameters, "name").is_some_and(|name| filter::is_filtered(&name))
        })
    })
}

/// A body that tells the request's [`Secrets`] what passes.
struct Tee {
    body: Body,
    state: Arc<State>,
}

impl HttpBody for Tee {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Bytes>, Self::Error>>> {
        let polled = Pin::new(&mut self.body).poll_frame(cx);
        if let Poll::Ready(Some(Ok(frame))) = &polled
            && let Some(bytes) = frame.data_ref()
        {
            self.state.secrets.change(|sources| {
                if let Some(kept) = &mut sources.body {
                    kept.feed(bytes);
                }
            });
        }
        polled
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> http_body::SizeHint {
        self.body.size_hint()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn multipart() -> (String, HeaderMap) {
        let body = "--b1\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"a.png\"\r\n\
                    Content-Type: image/png\r\n\r\n\r\n--b\r\npassword\r\n--b1\r\n\
                    content-disposition: form-data; name=\"user[password]\"\r\n\r\nhunter2-x\r\n--b1\r\n\
                    Content-Disposition: form-data; name=\"title\"\r\n\r\nhello\r\n--b1\r\n\
                    Content-Disposition: form-data; name=\"api_token\"\r\n\r\n\r\n--b1\r\n\
                    Content-Disposition: form-data; name=otp\r\n\r\n123456\r\n--b1--\r\n";
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            "multipart/form-data; charset=utf-8; boundary=\"b1\""
                .parse()
                .expect("header"),
        );
        (body.to_string(), headers)
    }

    #[test]
    fn multipart_fields_are_found_however_the_body_is_cut() {
        let (body, headers) = multipart();
        for size in [1, 2, 7, 50, body.len()] {
            let mut kept = Kept::of(&headers).expect("multipart");
            for chunk in body.as_bytes().chunks(size) {
                kept.feed(chunk);
            }
            let Kept::Multipart(parts) = kept else {
                panic!("not multipart");
            };
            assert_eq!(
                parts.values,
                ["hunter2-x", "", "123456"],
                "chunks of {size}"
            );
        }
    }

    #[test]
    fn a_file_is_not_kept() {
        let (_, headers) = multipart();
        let mut kept = Kept::of(&headers).expect("multipart");
        kept.feed(
            b"--b1\r\nContent-Disposition: form-data; name=\"token\"; filename=\"t\"\r\n\r\n",
        );
        kept.feed(&vec![b'x'; 1024 * 1024]);
        let Kept::Multipart(parts) = kept else {
            panic!("not multipart");
        };
        assert!(parts.pending.len() < 16, "{}", parts.pending.len());
        assert!(parts.values.is_empty());
    }

    #[test]
    fn credentials_in_headers_are_found() {
        let mut headers = HeaderMap::new();
        for (name, value) in [
            ("authorization", "Bearer t0ken.abc"),
            (
                "cookie",
                "theme=dark; _app_session=0123456789abcdef; csrf_token=x1y2",
            ),
            ("x-api-key", "k-1"),
            ("x-request-id", "r-1"),
        ] {
            headers.insert(name, value.parse().expect("header"));
        }
        let sources = Sources {
            headers,
            uri: "/a?token=q-1&page=2".parse().expect("uri"),
            ..Sources::default()
        };
        assert_eq!(
            sources.read(),
            [
                "0123456789abcdef",
                "Bearer t0ken.abc",
                "t0ken.abc",
                "x1y2",
                "k-1",
                "q-1"
            ]
        );
    }

    #[cfg(any(loco_db, feature = "auth"))]
    #[test]
    fn the_password_of_basic_auth_is_found() {
        let mut found = Vec::new();
        authorization("Basic YW5uOnB3LTE=", &mut found);
        assert_eq!(
            found,
            ["Basic YW5uOnB3LTE=", "YW5uOnB3LTE=", "pw-1", "ann:pw-1"]
        );
    }
}
