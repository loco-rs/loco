//! What the request being served sent under filtered names, in its headers,
//! path, query and body, so that [`scrub`](super::scrub) finds the values
//! where no name stands next to them.
//!
//! Whether a header, parameter or field can hold a secret is decided by its
//! name when it arrives, and only those are kept: a request that sends none
//! keeps nothing. Values are read from them when the first text is scrubbed.

use std::{
    borrow::Cow,
    cell::Cell,
    fmt,
    pin::Pin,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, PoisonError,
    },
    task::{Context, Poll},
};

use axum::{
    body::{Body, Bytes, HttpBody},
    extract::{RawPathParams, Request},
    http::{header, HeaderMap, HeaderValue, Uri},
};
use serde::{
    de::{DeserializeSeed, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer,
};
use serde_json::Value;

use super::{filter, long_body, scrub, serving, State};

/// What is kept of a JSON or form body: axum's own default limit for one. A
/// longer one is read as it passes, and only its secrets are kept.
const MAX_BODY: usize = 2 * 1024 * 1024;
/// What is kept of one multipart text field, and of a part's headers.
const MAX_FIELD: usize = 64 * 1024;
/// A cookie shorter than this is a preference (`theme=dark`), not a secret,
/// unless its name is filtered. `configure-logging.md` names it.
const COOKIE: usize = 8;
/// The first name of a form with no content type is at most this long.
const FIRST_NAME: usize = 256;

/// The secrets of one request.
#[derive(Default)]
pub(super) struct Secrets {
    sources: Mutex<Sources>,
    /// It is in [`serving`]'s list.
    listed: AtomicBool,
}

thread_local! {
    /// This thread reads or changes the secrets of a request.
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
struct Sources {
    headers: Vec<(Holds, HeaderValue)>,
    /// With a query.
    uri: Option<Uri>,
    /// Values already read, of the path and of a body the log has read.
    found: Vec<String>,
    body: Option<Kept>,
    /// Something arrived since `values` was made.
    stale: bool,
    values: Vec<String>,
    /// A body already read had a value that could not be told.
    missed_before: bool,
    /// There may be one that is not in `values`.
    missed: bool,
}

/// What a header holds.
#[derive(Clone, Copy)]
enum Holds {
    Authorization,
    Cookies,
    Secret,
}

impl Secrets {
    /// What is known before the request is routed.
    pub(super) fn new(req: &Request) -> Self {
        Self {
            sources: Mutex::new(Sources::of(req.headers(), req.uri())),
            listed: AtomicBool::new(false),
        }
    }

    /// Nothing from inside itself: a panic hook may ask there.
    fn locked<R>(&self, f: impl FnOnce(&mut Sources) -> R) -> Option<R> {
        if BUSY.replace(true) {
            return None;
        }
        let _free = FreeAgain;
        let mut sources = self.sources.lock().unwrap_or_else(PoisonError::into_inner);
        Some(f(&mut sources))
    }

    /// `f` on the values, the longest first.
    pub(super) fn with(&self, f: impl FnOnce(&[String])) {
        self.locked(|sources| {
            sources.refresh();
            f(&sources.values);
        });
    }

    /// Whether the request sent, or may have sent, a value under a filtered
    /// name that [`with`](Self::with) does not have.
    pub(super) fn missed(&self) -> bool {
        self.locked(|sources| {
            sources.refresh();
            sources.missed
        })
        .unwrap_or_default()
    }

    /// Whether the request sent anything that can hold a secret.
    pub(super) fn any(&self) -> bool {
        self.locked(|sources| sources.stale || !sources.values.is_empty())
            .unwrap_or_default()
    }

    /// Says that it is listed, and whether it was not yet.
    pub(super) fn list(&self) -> bool {
        !self.listed.swap(true, Ordering::Relaxed)
    }

    pub(super) fn is_listed(&self) -> bool {
        self.listed.load(Ordering::Relaxed)
    }

    fn change(&self, f: impl FnOnce(&mut Sources)) {
        self.locked(|sources| {
            f(sources);
            sources.stale = true;
        });
        if !self.is_listed() {
            serving::list_current();
        }
    }

    /// The parameters in the path of the route `parts` matched.
    pub(super) fn keep_path(&self, path: &RawPathParams) {
        let mut secret = path
            .iter()
            .filter(|(name, _)| filter::is_filtered(name))
            .map(|(_, value)| value.to_string())
            .peekable();
        if secret.peek().is_some() {
            self.change(|sources| sources.found.extend(secret));
        }
    }

    /// A form body already read.
    pub(super) fn keep_form(&self, bytes: &[u8]) {
        let mut found = Vec::new();
        pairs(bytes, &mut found);
        self.keep(found);
    }

    /// A JSON body already read, of which not every value is in the parameters.
    pub(super) fn keep_json(&self, bytes: &[u8]) {
        let mut found = Vec::new();
        if !json(bytes, &mut found) {
            self.change(|sources| sources.missed_before = true);
        }
        self.keep(found);
    }

    /// Values under filtered names in a body already read.
    pub(super) fn keep(&self, values: Vec<String>) {
        if !values.is_empty() {
            self.change(|sources| sources.found.extend(values));
        }
    }
}

struct FreeAgain;

impl Drop for FreeAgain {
    fn drop(&mut self) {
        BUSY.set(false);
    }
}

/// `body`, kept as the handler reads it.
pub(super) fn keep_body(headers: &HeaderMap, body: Body, state: &Arc<State>) -> Body {
    if body.is_end_stream() {
        return body;
    }
    let kept = Kept::of(headers);
    state.secrets.change(|sources| sources.body = Some(kept));
    let state = state.clone();
    Body::new(Tee { body, state })
}

impl Sources {
    fn of(headers: &HeaderMap, uri: &Uri) -> Self {
        let filter = crate::logger::filter::current();
        let headers: Vec<_> = headers
            .iter()
            .filter_map(|(name, value)| {
                let holds =
                    if *name == header::AUTHORIZATION || *name == header::PROXY_AUTHORIZATION {
                        Holds::Authorization
                    } else if *name == header::COOKIE {
                        Holds::Cookies
                    } else if filter.matches_header(name.as_str()) {
                        Holds::Secret
                    } else {
                        return None;
                    };
                Some((holds, value.clone()))
            })
            .collect();
        let uri = uri.query().is_some().then(|| uri.clone());
        Self {
            stale: !headers.is_empty() || uri.is_some(),
            headers,
            uri,
            ..Self::default()
        }
    }

    fn refresh(&mut self) {
        if self.stale {
            self.stale = false;
            let (values, all) = self.read();
            self.values = values;
            self.missed = !all || self.missed_before;
        }
    }

    /// The values, and whether that is all of them.
    fn read(&self) -> (Vec<String>, bool) {
        let mut found = self.found.clone();
        for (holds, value) in &self.headers {
            let value = String::from_utf8_lossy(value.as_bytes());
            match holds {
                Holds::Authorization => authorization(&value, &mut found),
                Holds::Cookies => cookies(&value, &mut found),
                Holds::Secret => found.push(value.into_owned()),
            }
        }
        if let Some(query) = self.uri.as_ref().and_then(Uri::query) {
            pairs(query.as_bytes(), &mut found);
        }
        let all = match &self.body {
            Some(Kept::Json(bytes)) => json(&bytes.whole(), &mut found),
            Some(Kept::Form(bytes)) => {
                pairs(&bytes.whole(), &mut found);
                true
            }
            Some(Kept::LongJson(scan)) => scan.values(&mut found),
            Some(Kept::LongForm(scan)) => scan.values(&mut found),
            Some(Kept::Multipart(parts)) => {
                found.extend(parts.values.iter().cloned());
                !parts.missed && parts.at != Part::Content { keep: true }
            }
            // One that ends before it can be told what it is holds no name.
            Some(Kept::Unnamed(_) | Kept::Other) | None => true,
        };
        (scrub::longest_first(found), all)
    }
}

/// The values under filtered names in the JSON `bytes`, also one whose name
/// comes again and those before a syntax error: an extractor stops at the
/// first value it refuses and quotes it. Several values may follow each other.
/// Says whether that is all of them.
pub(super) fn json(bytes: &[u8], found: &mut Vec<String>) -> bool {
    let before = found.len();
    let mut json = serde_json::Deserializer::from_slice(bytes);
    while json.end().is_err() {
        let fields = Fields {
            hidden: false,
            found: &mut *found,
        };
        if fields.deserialize(&mut json).is_err() {
            // The scanner goes on after an error.
            found.truncate(before);
            let mut scan = long_body::Json::new(MAX_BODY);
            scan.feed(bytes);
            return scan.values(found);
        }
    }
    true
}

struct Fields<'a> {
    hidden: bool,
    found: &'a mut Vec<String>,
}

impl Fields<'_> {
    #[allow(clippy::unnecessary_wraps, reason = "what each `visit_*` returns")]
    fn scalar<E>(self, value: impl Into<Value>) -> Result<(), E> {
        scrub::collect(&value.into(), self.hidden, self.found);
        Ok(())
    }
}

impl<'de> DeserializeSeed<'de> for Fields<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Fields<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_bool<E>(self, value: bool) -> Result<(), E> {
        self.scalar(value)
    }

    fn visit_i64<E>(self, value: i64) -> Result<(), E> {
        self.scalar(value)
    }

    fn visit_u64<E>(self, value: u64) -> Result<(), E> {
        self.scalar(value)
    }

    fn visit_f64<E>(self, value: f64) -> Result<(), E> {
        self.scalar(value)
    }

    fn visit_str<E>(self, value: &str) -> Result<(), E> {
        if self.hidden {
            return self.scalar(value);
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<(), A::Error> {
        while items
            .next_element_seed(Fields {
                found: &mut *self.found,
                ..self
            })?
            .is_some()
        {}
        Ok(())
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<(), A::Error> {
        while let Some(name) = fields.next_key::<Cow<'de, str>>()? {
            fields.next_value_seed(Fields {
                hidden: self.hidden || filter::is_filtered(&name),
                found: self.found,
            })?;
        }
        Ok(())
    }
}

/// A JSON value, and whether a name in it came twice: only the last value of
/// one is in it.
pub(super) struct Params {
    pub(super) value: Value,
    pub(super) repeated: bool,
}

impl<'de> Deserialize<'de> for Params {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut repeated = false;
        let value = Build(&mut repeated).deserialize(deserializer)?;
        Ok(Self { value, repeated })
    }
}

/// How `serde_json` hands over a number, in a map with this one name, when an
/// app turns on its `arbitrary_precision` feature.
const ARBITRARY_PRECISION: &str = "$serde_json::private::Number";

struct Build<'a>(&'a mut bool);

impl<'de> DeserializeSeed<'de> for Build<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Build<'_> {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON")
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_string<E>(self, value: String) -> Result<Value, E> {
        Ok(value.into())
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Value, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = items.next_element_seed(Build(self.0))? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<Value, A::Error> {
        let mut values = serde_json::Map::new();
        while let Some(name) = fields.next_key::<String>()? {
            let value = fields.next_value_seed(Build(self.0))?;
            if values.insert(name, value).is_some() {
                *self.0 = true;
            }
        }
        if let Some(Value::String(digits)) = values.get(ARBITRARY_PRECISION)
            && let Ok(number) = serde_json::from_str(digits)
        {
            return Ok(Value::Number(number));
        }
        Ok(Value::Object(values))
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
    Json(Pieces),
    Form(Pieces),
    /// Longer than [`MAX_BODY`].
    LongJson(Box<long_body::Json>),
    LongForm(Box<long_body::Form>),
    Multipart(Parts),
    /// Its content type is another one, or missing: a handler may read it as
    /// JSON or a form all the same. How it starts tells.
    Unnamed(Pieces),
    Other,
}

impl Kept {
    fn of(headers: &HeaderMap) -> Self {
        let content_type = headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let (mime, parameters) = content_type.split_once(';').unwrap_or((content_type, ""));
        let mime = mime.trim();
        let is = |name: &str| mime.eq_ignore_ascii_case(name);
        let suffix = mime.len().checked_sub(5).and_then(|at| mime.get(at..));
        if is("application/json") || suffix.is_some_and(|end| end.eq_ignore_ascii_case("+json")) {
            Self::Json(Pieces::default())
        } else if is("application/x-www-form-urlencoded") {
            Self::Form(Pieces::default())
        } else if is("multipart/form-data")
            && let Some(boundary) = parameter(parameters, "boundary")
        {
            Self::Multipart(Parts::new(&boundary))
        } else {
            Self::Unnamed(Pieces::default())
        }
    }

    fn feed(&mut self, bytes: &Bytes) {
        match self {
            Self::Json(kept) if !kept.has_room(bytes) => {
                let mut scan = Box::new(long_body::Json::new(MAX_BODY));
                for piece in [&kept.first[..], &kept.rest, bytes] {
                    scan.feed(piece);
                }
                *self = Self::LongJson(scan);
            }
            Self::Form(kept) if !kept.has_room(bytes) => {
                let mut scan = Box::new(long_body::Form::new(MAX_BODY));
                for piece in [&kept.first[..], &kept.rest, bytes] {
                    scan.feed(piece);
                }
                *self = Self::LongForm(scan);
            }
            Self::Json(kept) | Self::Form(kept) => kept.add(bytes),
            Self::LongJson(scan) => scan.feed(bytes),
            Self::LongForm(scan) => scan.feed(bytes),
            Self::Multipart(parts) => parts.feed(bytes),
            Self::Unnamed(kept) => {
                let start = if kept.first.is_empty() {
                    told(bytes)
                } else {
                    told(&[&kept.whole()[..], bytes].concat())
                };
                let kept = std::mem::take(kept);
                let of = match start {
                    Told::Json => Self::Json,
                    Told::Form => Self::Form,
                    Told::NotYet => {
                        let mut kept = kept;
                        kept.add(bytes);
                        *self = Self::Unnamed(kept);
                        return;
                    }
                    Told::Other => {
                        *self = Self::Other;
                        return;
                    }
                };
                *self = of(kept);
                self.feed(bytes);
            }
            Self::Other => {}
        }
    }
}

/// What the start of a body with no known content type tells.
enum Told {
    Json,
    Form,
    Other,
    NotYet,
}

fn told(start: &[u8]) -> Told {
    let text = start.trim_ascii_start();
    let is_name = |b: &u8| {
        b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'[' | b']' | b'%' | b'+')
    };
    match text.first() {
        None if start.len() <= FIRST_NAME => Told::NotYet,
        // Only JSON may start with blanks.
        Some(b'{' | b'[') | None => Told::Json,
        Some(_) => match text.iter().position(|b| !is_name(b)) {
            Some(end) if end > 0 && end <= FIRST_NAME && text[end] == b'=' => Told::Form,
            None if text.len() <= FIRST_NAME => Told::NotYet,
            _ => Told::Other,
        },
    }
}

/// A body as it arrived: shared with the handler, not copied, unless it comes
/// in many small pieces.
#[derive(Default)]
struct Pieces {
    first: Bytes,
    rest: Vec<u8>,
}

impl Pieces {
    fn has_room(&self, bytes: &Bytes) -> bool {
        self.first.len() + self.rest.len() + bytes.len() <= MAX_BODY
    }

    fn add(&mut self, bytes: &Bytes) {
        if self.first.is_empty() {
            self.first = bytes.clone();
        } else {
            self.rest.extend_from_slice(bytes);
        }
    }

    fn whole(&self) -> Cow<'_, [u8]> {
        if self.rest.is_empty() {
            Cow::Borrowed(&self.first)
        } else {
            Cow::Owned([&self.first[..], &self.rest].concat())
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
    /// A filtered field, or a part's headers, were too long to keep.
    missed: bool,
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
            missed: false,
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
                            self.missed = true;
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
                            self.missed |= keep;
                            self.at = Part::Content { keep: false };
                            from += rest.len().saturating_sub(self.delimiter.len() - 1);
                        }
                        break;
                    };
                    if keep {
                        match std::str::from_utf8(&rest[..end]) {
                            Ok(text) => self.values.push(text.to_string()),
                            Err(_) => self.missed = true,
                        }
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
    fn a_body_is_kept_without_a_copy_until_it_is_searched() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            "application/vnd.api+JSON; charset=utf-8".parse().unwrap(),
        );
        let body = Bytes::from(r#"{"password":"hunter2-x","title":"hello"}"#);
        let mut kept = None;
        let counted = allocation_counter::measure(|| {
            let mut json = Kept::of(&headers);
            json.feed(&body);
            kept = Some(json);
        });
        assert_eq!(counted.count_total, 0);
        let sources = Sources {
            body: kept,
            ..Sources::default()
        };
        assert_eq!(sources.read().0, ["hunter2-x"]);

        for at in 1..body.len() {
            let mut kept = Kept::of(&headers);
            kept.feed(&body.slice(..at));
            kept.feed(&body.slice(at..));
            let sources = Sources {
                body: Some(kept),
                ..Sources::default()
            };
            assert_eq!(sources.read().0, ["hunter2-x"], "cut at {at}");
        }
    }

    #[test]
    fn multipart_fields_are_found_however_the_body_is_cut() {
        let (body, headers) = multipart();
        for size in [1, 2, 7, 50, body.len()] {
            let mut kept = Kept::of(&headers);
            for chunk in body.as_bytes().chunks(size) {
                kept.feed(&Bytes::copy_from_slice(chunk));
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
    fn json_is_searched_up_to_an_error_and_under_every_name() {
        for (body, expected) in [
            (
                r#"{"password":"hunter2","password":1}"#,
                &["hunter2", "1"][..],
            ),
            (r#"{"user":{"token":"a-1"},"user":2}"#, &["a-1"]),
            (r#"{"password":"hunter2","title":"#, &["hunter2"]),
            (
                r#"{"password":[-7,1.5,true,null,{"a":"b"}]}"#,
                &["-7", "1.5", "`true`", "b"],
            ),
            (r#"[{"title":"x","count":3},{"token":"y"}]"#, &["y"]),
            ("no json", &[]),
        ] {
            let mut found = Vec::new();
            json(body.as_bytes(), &mut found);
            assert_eq!(found, expected, "{body}");
        }
    }

    #[test]
    fn parameters_are_read_as_serde_json_reads_them() {
        for (body, repeated) in [
            (r#"{"b":[1,-2,1.5,"x\ny",true,null],"a":{"c":{}}}"#, false),
            (r#"{"a":1,"b":2,"a":{"c":3}}"#, true),
            (r#"{"a":{"c":3,"c":4}}"#, true),
            ("18446744073709551615", false),
        ] {
            let read: Params = serde_json::from_str(body).expect("json");
            assert_eq!(read.repeated, repeated, "{body}");
            assert_eq!(
                read.value.to_string(),
                serde_json::from_str::<Value>(body)
                    .expect("json")
                    .to_string()
            );
        }
        let read: Params =
            serde_json::from_str(r#"{"a":{"$serde_json::private::Number":"1.5"}}"#).expect("json");
        assert_eq!(read.value, serde_json::json!({"a": 1.5}));
    }

    #[test]
    fn a_body_with_another_content_type_is_known_by_its_start() {
        let read = |body: &str, size: usize| {
            let mut kept = Kept::of(&HeaderMap::new());
            for chunk in body.as_bytes().chunks(size) {
                kept.feed(&Bytes::copy_from_slice(chunk));
            }
            let sources = Sources {
                body: Some(kept),
                ..Sources::default()
            };
            sources.read().0
        };
        for (body, expected) in [
            ("\r\n {\"password\":\"hunter2-x\"}", &["hunter2-x"][..]),
            ("[{\"password\":\"hunter2-x\"}]", &["hunter2-x"]),
            ("user[password]=hunter2-x&a=b", &["hunter2-x"]),
            (
                "{\"token\":\"a-1\"}\n{\"token\":\"b-22\"}\n",
                &["b-22", "a-1"],
            ),
            ("password", &[]),
            ("Dear sir, password=hunter2-x", &[]),
            ("\u{89}PNG password=hunter2-x", &[]),
            ("", &[]),
        ] {
            for size in [1, 3, body.len().max(1)] {
                assert_eq!(read(body, size), expected, "{body} in chunks of {size}");
            }
        }

        let mut kept = Kept::of(&HeaderMap::new());
        kept.feed(&vec![b'x'; FIRST_NAME + 1].into());
        assert!(matches!(kept, Kept::Other));
    }

    #[test]
    fn a_file_is_not_kept() {
        let (_, headers) = multipart();
        let mut kept = Kept::of(&headers);
        kept.feed(&Bytes::from_static(
            b"--b1\r\nContent-Disposition: form-data; name=\"token\"; filename=\"t\"\r\n\r\n",
        ));
        kept.feed(&vec![b'x'; 1024 * 1024].into());
        let Kept::Multipart(parts) = kept else {
            panic!("not multipart");
        };
        assert!(parts.pending.len() < 16, "{}", parts.pending.len());
        assert!(parts.values.is_empty());
    }

    /// Whether every value was kept, of `body` cut in chunks of `size`.
    fn all_kept(headers: &HeaderMap, body: &[u8], size: usize) -> bool {
        let mut kept = Kept::of(headers);
        for chunk in body.chunks(size) {
            kept.feed(&Bytes::copy_from_slice(chunk));
        }
        let sources = Sources {
            body: Some(kept),
            ..Sources::default()
        };
        sources.read().1
    }

    #[test]
    fn a_part_too_long_to_keep_is_told() {
        let (short, headers) = multipart();
        let part = |headers: &str, text: &[u8]| {
            let start = format!("--b1\r\nContent-Disposition: form-data; {headers}\r\n\r\n");
            [start.as_bytes(), text, b"\r\n--b1--\r\n"].concat()
        };
        let long = vec![b'x'; 3 * MAX_FIELD];
        let long_name = format!("name=\"password{}\"", "x".repeat(3 * MAX_FIELD));
        for size in [1, 7, MAX_FIELD - 1, MAX_FIELD, MAX_FIELD + 1, usize::MAX] {
            let all = |body: &[u8]| all_kept(&headers, body, size);
            assert!(all(short.as_bytes()), "chunks of {size}");
            assert!(all(&part("name=title", &long)), "chunks of {size}");
            assert!(!all(&part("name=token", b"\xff\xfe")), "chunks of {size}");
            // Whole in one chunk, it needs no room.
            if size <= MAX_FIELD {
                assert!(!all(&part("name=token", &long)), "chunks of {size}");
                assert!(!all(&part(&long_name, b"x")), "chunks of {size}");
            }
        }
        // The handler may show what has come of a field.
        let cut = b"--b1\r\nContent-Disposition: form-data; name=otp\r\n\r\n1234";
        assert!(!all_kept(&headers, cut, 5));
    }

    #[test]
    fn a_body_that_cannot_be_read_to_its_end_is_told() {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        let deep = format!(r#"{}{{"token":"a-1"}}"#, "[".repeat(200));
        for (body, all) in [
            (&br#"{"password":"hunter2","title":"#[..], true),
            (br#"{"title":x,"password":"hunter2"}"#, true),
            (br#"{"password":"hunter2"#, false),
            (b"{\"password\":\"hunter2\xff\"}", false),
            (b"{\"password\":\"hunter2\n\"}", false),
            (br#"{"password":hunter2}"#, false),
            (deep.as_bytes(), false),
        ] {
            for size in [1, 7, body.len()] {
                let text = String::from_utf8_lossy(body);
                assert_eq!(all_kept(&headers, body, size), all, "{text} by {size}");
            }
        }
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
        let uri = "/a?token=q-1&page=2".parse().expect("uri");
        let sources = Sources::of(&headers, &uri);
        assert_eq!(
            sources.headers.len(),
            3,
            "a header without a secret is kept"
        );
        assert_eq!(
            sources.read().0,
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
