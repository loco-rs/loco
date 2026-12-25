//! Signed and encrypted cookies keyed off
//! `auth.session.secret` — Rails' `cookies.signed` / `cookies.encrypted`.
//!
//! A **signed** cookie is readable by the browser but tamper-evident: any
//! change to its value, or a value signed with another key, reads back as
//! absent. An **encrypted** cookie is also confidential.
//!
//! ```rust
//! use loco_rs::prelude::*;
//! use loco_rs::auth::cookies::SignedCookies;
//!
//! async fn remember_theme(cookies: SignedCookies) -> Result<impl IntoResponse> {
//!     let cookie = cookies.options().cookie("theme", "dark");
//!     Ok((cookies.add(cookie), "saved"))
//! }
//!
//! async fn theme(cookies: SignedCookies) -> Result<Response> {
//!     let theme = cookies.get("theme").map(|c| c.value().to_string());
//!     format::json(theme)
//! }
//! ```
//!
//! A production app does not start when `auth.session.secret` is unset, short
//! or a development one (anyone could forge cookies), and `cargo loco doctor -e
//! production` reports it.
//!
//! [`seal`]/[`unseal`] put an expiry *inside* the signed value, so a cookie
//! stops being accepted at a server-chosen time no matter what the browser
//! does with `Max-Age`. The session and the OAuth state cookie use them.

use std::{cell::RefCell, sync::OnceLock};

use axum::{
    extract::{FromRef, FromRequestParts},
    http::{header, request::Parts, HeaderMap, HeaderValue},
    response::{IntoResponseParts, ResponseParts},
};
pub use axum_extra::extract::cookie::PrivateCookieJar;
pub use axum_extra::extract::cookie::{Cookie, Key, SameSite, SignedCookieJar};
use base64::{
    encoded_len, engine::general_purpose::URL_SAFE_NO_PAD, write::EncoderStringWriter, Engine as _,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha512};

use crate::{
    app::AppContext,
    config::{Config, SessionConfig, DEV_SESSION_SECRET},
    environment::Environment,
    Error, Result,
};

/// Default session cookie name.
pub const DEFAULT_SESSION_COOKIE: &str = "loco_session";
/// Default session lifetime: 30 days.
pub const DEFAULT_SESSION_MAX_AGE: u64 = 60 * 60 * 24 * 30;

/// Derives the cookie [`Key`] from a secret of any length.
///
/// `cookie::Key` wants 64 bytes (32 for signing, 32 for encryption).
/// SHA-512 over a domain-separated secret gives exactly that, so a short
/// human-chosen secret still yields a full-width key — it is only as strong
/// as the secret, which is what the doctor check is for.
#[must_use]
pub fn derive_key(secret: &str) -> Key {
    let mut hasher = Sha512::new();
    hasher.update(b"loco-rs cookie key v1\0");
    hasher.update(secret.as_bytes());
    Key::from(&hasher.finalize())
}

/// Whether `config` leaves the session secret at its development default.
#[must_use]
pub fn uses_default_secret(config: &Config) -> bool {
    crate::config::uses_default_session_secret(config)
}

fn session_config(config: &Config) -> Option<&SessionConfig> {
    config.auth.as_ref().and_then(|a| a.session.as_ref())
}

/// The cookie key for this app.
///
/// # Errors
///
/// In production, when `auth.session.secret` is unset, public, or too easy to
/// guess.
pub fn key(ctx: &AppContext) -> Result<Key> {
    kept_key(ctx).cloned()
}

/// [`key`], worked out once per context: every request with a cookie asks.
fn kept_key(ctx: &AppContext) -> Result<&Key> {
    if let Some(key) = ctx.cookie_key().get() {
        return Ok(key);
    }
    let key = key_for(&ctx.config, &ctx.environment)?;
    Ok(ctx.cookie_key().get_or_init(|| key))
}

/// [`key`] from a config and environment, for code without an `AppContext`.
///
/// # Errors
///
/// In production, when `auth.session.secret` is unset, public, or too easy to
/// guess.
pub fn key_for(config: &Config, environment: &Environment) -> Result<Key> {
    LAST_KEY
        .try_with(|last| {
            if let Some(key) = last
                .borrow()
                .as_ref()
                .and_then(|l| l.get(config, environment))
            {
                return Ok(key);
            }
            let key = checked_key(config, environment)?;
            *last.borrow_mut() = Some(LastKey::new(config, environment, key.clone()));
            Ok(key)
        })
        // The thread is ending.
        .unwrap_or_else(|_| checked_key(config, environment))
}

thread_local! {
    /// The key this thread made last. Requests ask for the same one each
    /// time, and checking the secret and hashing it costs more than the rest
    /// of reading a cookie. A refused secret is checked again every time.
    static LAST_KEY: RefCell<Option<LastKey>> = const { RefCell::new(None) };
}

/// A key and everything it was decided from.
struct LastKey {
    secret: Option<String>,
    production: bool,
    development_secrets: crate::config::DevelopmentSecrets,
    key: Key,
}

impl LastKey {
    fn new(config: &Config, environment: &Environment, key: Key) -> Self {
        Self {
            secret: configured_secret(config).map(str::to_string),
            production: *environment == Environment::Production,
            development_secrets: config.development_secrets.clone(),
            key,
        }
    }

    fn get(&self, config: &Config, environment: &Environment) -> Option<Key> {
        (self.secret.as_deref() == configured_secret(config)
            && self.production == (*environment == Environment::Production)
            && self.development_secrets == config.development_secrets)
            .then(|| self.key.clone())
    }
}

fn configured_secret(config: &Config) -> Option<&str> {
    session_config(config).and_then(|s| s.secret.as_deref())
}

/// The key for `config`, once its secret is found good enough.
fn checked_key(config: &Config, environment: &Environment) -> Result<Key> {
    static WARNED: OnceLock<()> = OnceLock::new();
    if *environment == Environment::Production
        && let Some(problem) = crate::config::session_secret_problem(config)
    {
        tracing::error!("refusing to sign cookies: {problem}");
        return Err(Error::Message(problem));
    }
    if uses_default_secret(config) {
        WARNED.get_or_init(|| {
            tracing::warn!(
                "auth.session.secret is not set; signing cookies with the development default"
            );
        });
        return Ok(derive_key(DEV_SESSION_SECRET));
    }
    Ok(derive_key(
        configured_secret(config).unwrap_or(DEV_SESSION_SECRET),
    ))
}

fn is_https(config: &Config) -> bool {
    config
        .server
        .host
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

/// What to tell the owner of a production app served at an `http://` address
/// who has not said what the cookies should be: they are `Secure`, and a
/// browser sends those over https only.
pub(crate) fn plain_http_warning(config: &Config, environment: &Environment) -> Option<String> {
    let host = &config.server.host;
    let unset = session_config(config).and_then(|s| s.secure).is_none();
    let plain = host
        .get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("http://"));
    (*environment == Environment::Production && unset && plain).then(|| {
        format!(
            "server.host is `{host}`, but cookies are `Secure` in production and browsers send \
             those over https only, so nobody can stay signed in over http. Use an `https://` \
             address, or set `auth.session.secure: false`"
        )
    })
}

/// Cookie attributes Loco applies to the cookies it sets: `Path=/`,
/// `HttpOnly`, `SameSite=Lax`, `Secure` on https and in production, and a
/// `Max-Age`.
///
/// `SameSite=Lax` (not `Strict`) is deliberate: the OAuth callback is a
/// top-level navigation *from the provider's site*, and a `Strict` cookie is
/// not sent on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookieOptions {
    /// Set the `Secure` flag.
    pub secure: bool,
    /// `Max-Age` in seconds; `None` for a browser-session cookie.
    pub max_age: Option<u64>,
}

impl CookieOptions {
    /// The options `config` asks for, with `max_age` from
    /// `auth.session.max_age`.
    ///
    /// `secure` is `auth.session.secure`; without it, on in production and
    /// wherever `server.host` starts with `https://`.
    #[must_use]
    pub fn from_config(config: &Config, environment: &Environment) -> Self {
        let session = session_config(config);
        let secure = session
            .and_then(|s| s.secure)
            .unwrap_or_else(|| *environment == Environment::Production || is_https(config));
        Self {
            secure,
            max_age: Some(
                session
                    .and_then(|s| s.max_age)
                    .unwrap_or(DEFAULT_SESSION_MAX_AGE),
            ),
        }
    }

    /// Same options with another `Max-Age`.
    #[must_use]
    pub const fn with_max_age(mut self, max_age: Option<u64>) -> Self {
        self.max_age = max_age;
        self
    }

    /// A cookie carrying these attributes.
    #[must_use]
    pub fn cookie(&self, name: impl Into<String>, value: impl Into<String>) -> Cookie<'static> {
        let mut builder = Cookie::build((name.into(), value.into()))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .secure(self.secure);
        if let Some(max_age) = self.max_age {
            let seconds = i64::try_from(max_age).unwrap_or(i64::MAX);
            builder = builder.max_age(cookie::time::Duration::seconds(seconds));
        }
        builder.build()
    }

    /// A cookie that deletes `name` (empty value, `Max-Age=0`), with the same
    /// path so the browser matches it.
    #[must_use]
    pub fn removal(&self, name: impl Into<String>) -> Cookie<'static> {
        let mut cookie = self.cookie(name, "");
        cookie.make_removal();
        cookie
    }
}

#[derive(Serialize, Deserialize)]
struct Sealed<T> {
    /// Unix seconds after which the value is rejected.
    exp: i64,
    v: T,
}

impl<T> Sealed<T> {
    fn new(v: T, ttl_seconds: u64) -> Self {
        let ttl = i64::try_from(ttl_seconds).unwrap_or(i64::MAX);
        let exp = crate::clock::now().timestamp().saturating_add(ttl);
        Self { exp, v }
    }
}

/// Encodes `value` with an expiry `ttl_seconds` from now, as cookie-safe
/// text (base64url JSON). Put the result in a signed or encrypted cookie;
/// [`unseal`] reads it back.
///
/// # Errors
///
/// When `value` does not serialize.
pub fn seal<T: Serialize>(value: &T, ttl_seconds: u64) -> Result<String> {
    let mut text = EncoderStringWriter::new(&URL_SAFE_NO_PAD);
    serde_json::to_writer(&mut text, &Sealed::new(value, ttl_seconds))?;
    Ok(text.into_inner())
}

/// How long [`seal`]'s result is, without making it.
pub(crate) fn sealed_len<T: Serialize>(value: &T, ttl_seconds: u64) -> Result<usize> {
    struct Count(usize);
    impl std::io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut json = Count(0);
    serde_json::to_writer(&mut json, &Sealed::new(value, ttl_seconds))?;
    Ok(encoded_len(json.0, false).unwrap_or(usize::MAX))
}

/// Reads a value written by [`seal`], or `None` when it is malformed or
/// expired.
#[must_use]
pub fn unseal<T: DeserializeOwned>(text: &str) -> Option<T> {
    unseal_at(text, crate::clock::now().timestamp())
}

pub(crate) fn unseal_at<T: DeserializeOwned>(text: &str, now: i64) -> Option<T> {
    let bytes = URL_SAFE_NO_PAD.decode(text).ok()?;
    let sealed: Sealed<T> = serde_json::from_slice(&bytes).ok()?;
    (sealed.exp > now).then_some(sealed.v)
}

/// How a jar protects the values it writes.
#[derive(Debug, Clone, Copy)]
enum Protection {
    Signed,
    Encrypted,
}

/// The cookies a request came with, and what is to change about them.
///
/// A cookie is verified when it is asked for: a request carries several, most
/// of them another reader's.
#[derive(Debug, Clone)]
struct Jar {
    received: Vec<HeaderValue>,
    /// At most one per name.
    changes: Vec<Change>,
    key: Key,
    protection: Protection,
}

#[derive(Debug, Clone)]
enum Change {
    /// Holds the plain value.
    Add(Cookie<'static>),
    Remove(Cookie<'static>),
}

impl Change {
    fn name(&self) -> &str {
        match self {
            Self::Add(cookie) | Self::Remove(cookie) => cookie.name(),
        }
    }
}

/// The parts of the `Cookie` headers `received` that may be the cookie `name`,
/// the last first.
fn pairs<'a>(
    received: impl DoubleEndedIterator<Item = &'a HeaderValue>,
    name: &str,
) -> impl Iterator<Item = &'a str> {
    received
        .rev()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.rsplit(';'))
        // Parsing copies, so not the ones that are plainly another.
        .filter(move |pair| {
            let sent = pair.split_once('=').map_or(*pair, |(name, _)| name).trim();
            sent == name || sent.contains('%')
        })
}

/// Whether a cookie `name` may be in `headers`: worth a jar to verify it.
pub(crate) fn may_hold(headers: &HeaderMap, name: &str) -> bool {
    pairs(headers.get_all(header::COOKIE).iter(), name)
        .next()
        .is_some()
}

impl Jar {
    fn new(headers: &HeaderMap, key: Key, protection: Protection) -> Self {
        Self {
            received: headers.get_all(header::COOKIE).iter().cloned().collect(),
            changes: Vec::new(),
            key,
            protection,
        }
    }

    /// The cookie `name` as the browser sent it, if it verifies. Of several,
    /// the last that does.
    fn received(&self, name: &str) -> Option<Cookie<'static>> {
        pairs(self.received.iter(), name)
            .filter_map(|pair| Cookie::parse_encoded(pair).ok())
            .filter(|cookie| cookie.name() == name)
            .find_map(|cookie| {
                let cookie = cookie.into_owned();
                let jar = ::cookie::CookieJar::new();
                match self.protection {
                    Protection::Signed => jar.signed(&self.key).verify(cookie),
                    Protection::Encrypted => jar.private(&self.key).decrypt(cookie),
                }
            })
    }

    fn get(&self, name: &str) -> Option<Cookie<'static>> {
        match self.changes.iter().find(|change| change.name() == name) {
            Some(Change::Add(cookie)) => Some(cookie.clone()),
            Some(Change::Remove(_)) => None,
            None => self.received(name),
        }
    }

    fn add(&mut self, cookie: Cookie<'static>) {
        self.changes.retain(|change| change.name() != cookie.name());
        self.changes.push(Change::Add(cookie));
    }

    /// Only a cookie the browser holds has to be removed there.
    fn remove(&mut self, removal: Cookie<'static>) {
        self.changes
            .retain(|change| change.name() != removal.name());
        if self.received(removal.name()).is_some() {
            self.changes.push(Change::Remove(removal));
        }
    }

    /// The `Set-Cookie` headers for the changes.
    fn write(self, headers: &mut HeaderMap) {
        for change in self.changes {
            let cookie = match change {
                Change::Remove(cookie) => cookie,
                Change::Add(cookie) => {
                    let name = cookie.name().to_string();
                    let mut jar = ::cookie::CookieJar::new();
                    match self.protection {
                        Protection::Signed => jar.signed_mut(&self.key).add(cookie),
                        Protection::Encrypted => jar.private_mut(&self.key).add(cookie),
                    }
                    let Some(cookie) = jar.get(&name) else {
                        continue;
                    };
                    cookie.clone()
                }
            };
            if let Ok(value) = HeaderValue::try_from(cookie.encoded().to_string()) {
                headers.append(header::SET_COOKIE, value);
            }
        }
    }

    /// The request's `Cookie` headers again, for axum-extra's jars.
    fn headers(received: Vec<HeaderValue>) -> HeaderMap {
        received
            .into_iter()
            .map(|value| (header::COOKIE, value))
            .collect()
    }
}

/// A signed cookie jar keyed off `auth.session.secret`.
///
/// Works like axum-extra's [`SignedCookieJar`]; [`get`](Self::get) returns only
/// cookies whose signature verifies. Return the jar from the handler (it is
/// [`IntoResponseParts`]) for additions and removals to reach the browser.
#[derive(Debug, Clone)]
pub struct SignedCookies {
    jar: Jar,
    options: CookieOptions,
}

impl SignedCookies {
    /// A jar over `headers`' cookies, verified with `key`.
    #[must_use]
    pub fn from_headers(headers: &HeaderMap, key: Key, options: CookieOptions) -> Self {
        Self {
            jar: Jar::new(headers, key, Protection::Signed),
            options,
        }
    }

    /// The verified cookie `name`, if present and untampered.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Cookie<'static>> {
        self.jar.get(name)
    }

    /// Signs and adds `cookie`.
    #[must_use]
    #[allow(clippy::should_implement_trait)] // mirrors axum-extra's jar API
    pub fn add(mut self, cookie: impl Into<Cookie<'static>>) -> Self {
        self.jar.add(cookie.into());
        self
    }

    /// Removes the cookie `name`, using the app's cookie attributes so the
    /// browser matches it.
    #[must_use]
    pub fn remove(mut self, name: &str) -> Self {
        self.jar.remove(self.options.removal(name));
        self
    }

    /// The app's cookie attributes, for building cookies to [`add`](Self::add).
    #[must_use]
    pub const fn options(&self) -> &CookieOptions {
        &self.options
    }

    /// The key this jar signs with.
    pub(crate) const fn key(&self) -> &Key {
        &self.jar.key
    }

    /// The same cookies and changes in an axum-extra jar.
    pub fn into_inner(self) -> SignedCookieJar {
        let jar = SignedCookieJar::from_headers(&Jar::headers(self.jar.received), self.jar.key);
        self.jar
            .changes
            .into_iter()
            .fold(jar, |jar, change| match change {
                Change::Add(cookie) => jar.add(cookie),
                Change::Remove(cookie) => jar.remove(cookie),
            })
    }
}

impl<S> FromRequestParts<S> for SignedCookies
where
    AppContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Error;

    // Header and config inspection only; the shape is axum's.
    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let ctx = AppContext::from_ref(state);
        Ok(Self::from_headers(
            &parts.headers,
            key(&ctx)?,
            CookieOptions::from_config(&ctx.config, &ctx.environment),
        ))
    }
}

impl IntoResponseParts for SignedCookies {
    type Error = std::convert::Infallible;

    fn into_response_parts(self, mut res: ResponseParts) -> Result<ResponseParts, Self::Error> {
        self.jar.write(res.headers_mut());
        Ok(res)
    }
}

/// An encrypted (AES-256-GCM) cookie jar keyed off `auth.session.secret`:
/// the browser can neither read nor alter the values.
#[derive(Debug, Clone)]
pub struct EncryptedCookies {
    jar: Jar,
    options: CookieOptions,
}

impl EncryptedCookies {
    /// A jar over `headers`' cookies, decrypted with `key`.
    #[must_use]
    pub fn from_headers(headers: &HeaderMap, key: Key, options: CookieOptions) -> Self {
        Self {
            jar: Jar::new(headers, key, Protection::Encrypted),
            options,
        }
    }

    /// The decrypted cookie `name`, if present and authentic.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Cookie<'static>> {
        self.jar.get(name)
    }

    /// Encrypts and adds `cookie`.
    #[must_use]
    #[allow(clippy::should_implement_trait)] // mirrors axum-extra's jar API
    pub fn add(mut self, cookie: impl Into<Cookie<'static>>) -> Self {
        self.jar.add(cookie.into());
        self
    }

    /// Removes the cookie `name`.
    #[must_use]
    pub fn remove(mut self, name: &str) -> Self {
        self.jar.remove(self.options.removal(name));
        self
    }

    /// The app's cookie attributes.
    #[must_use]
    pub const fn options(&self) -> &CookieOptions {
        &self.options
    }

    /// The same cookies and changes in an axum-extra jar.
    pub fn into_inner(self) -> PrivateCookieJar {
        let jar = PrivateCookieJar::from_headers(&Jar::headers(self.jar.received), self.jar.key);
        self.jar
            .changes
            .into_iter()
            .fold(jar, |jar, change| match change {
                Change::Add(cookie) => jar.add(cookie),
                Change::Remove(cookie) => jar.remove(cookie),
            })
    }
}

impl<S> FromRequestParts<S> for EncryptedCookies
where
    AppContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let ctx = AppContext::from_ref(state);
        Ok(Self::from_headers(
            &parts.headers,
            key(&ctx)?,
            CookieOptions::from_config(&ctx.config, &ctx.environment),
        ))
    }
}

impl IntoResponseParts for EncryptedCookies {
    type Error = std::convert::Infallible;

    fn into_response_parts(self, mut res: ResponseParts) -> Result<ResponseParts, Self::Error> {
        self.jar.write(res.headers_mut());
        Ok(res)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use axum::{
        http::{header, HeaderMap, HeaderValue},
        response::IntoResponse,
    };

    use super::*;

    /// The `name=value` pairs a response sets, as a browser would send them
    /// back.
    pub(crate) fn echo_cookies(res: &axum::response::Response) -> HeaderMap {
        let pairs: Vec<String> = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .filter_map(|v| v.split(';').next())
            .map(str::to_string)
            .collect();
        let mut headers = HeaderMap::new();
        if !pairs.is_empty() {
            headers.insert(
                header::COOKIE,
                HeaderValue::from_str(&pairs.join("; ")).unwrap(),
            );
        }
        headers
    }

    fn options() -> CookieOptions {
        CookieOptions {
            secure: false,
            max_age: Some(60),
        }
    }

    fn signed_response(key: &Key, name: &str, value: &str) -> axum::response::Response {
        let jar = SignedCookies::from_headers(&HeaderMap::new(), key.clone(), options());
        let cookie = jar.options().cookie(name.to_string(), value.to_string());
        (jar.add(cookie), "ok").into_response()
    }

    #[test]
    fn a_signed_cookie_round_trips() {
        let key = derive_key("a-secret-of-reasonable-length-for-testing");
        let res = signed_response(&key, "theme", "dark");
        let jar = SignedCookies::from_headers(&echo_cookies(&res), key, options());
        assert_eq!(jar.get("theme").unwrap().value(), "dark");
    }

    #[test]
    fn a_tampered_value_reads_as_absent() {
        let key = derive_key("a-secret-of-reasonable-length-for-testing");
        let res = signed_response(&key, "user", "1");
        let original = echo_cookies(&res)
            .get(header::COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        assert!(original.ends_with('1'));
        let forged = format!("{}2", &original[..original.len() - 1]);
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, HeaderValue::from_str(&forged).unwrap());

        let jar = SignedCookies::from_headers(&headers, key, options());
        assert!(jar.get("user").is_none(), "a changed value must not verify");
    }

    #[test]
    fn an_unsigned_value_reads_as_absent() {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, HeaderValue::from_static("user=1"));
        let jar = SignedCookies::from_headers(&headers, derive_key("k"), options());
        assert!(jar.get("user").is_none());
    }

    #[test]
    fn a_value_signed_with_another_key_reads_as_absent() {
        let res = signed_response(&derive_key("key-one"), "user", "1");
        let jar =
            SignedCookies::from_headers(&echo_cookies(&res), derive_key("key-two"), options());
        assert!(jar.get("user").is_none());
    }

    #[test]
    fn derived_keys_are_deterministic_and_distinct() {
        assert_eq!(derive_key("same").signing(), derive_key("same").signing());
        assert_ne!(derive_key("one").signing(), derive_key("two").signing());
    }

    #[test]
    fn sealed_values_expire() {
        let text = seal(&"payload", 60).unwrap();
        let now = chrono::Utc::now().timestamp();
        assert_eq!(unseal_at::<String>(&text, now).as_deref(), Some("payload"));
        assert_eq!(unseal_at::<String>(&text, now + 61), None);
        assert_eq!(unseal::<String>("not base64 !!"), None);
        assert_eq!(unseal::<String>(&URL_SAFE_NO_PAD.encode("{}")), None);
    }

    #[tokio::test]
    async fn sealed_values_expire_when_the_clock_travels() {
        let clock = crate::clock::Clock::system();
        clock.freeze();
        clock
            .scope(async {
                let text = seal(&"payload", 60).unwrap();
                clock.travel(chrono::Duration::seconds(59));
                assert_eq!(unseal::<String>(&text).as_deref(), Some("payload"));
                clock.travel(chrono::Duration::seconds(2));
                assert_eq!(unseal::<String>(&text), None);
            })
            .await;
    }

    #[test]
    fn cookie_attributes_are_secure_by_default() {
        let cookie = options().cookie("a", "b").to_string();
        assert_eq!(cookie, "a=b; HttpOnly; SameSite=Lax; Path=/; Max-Age=60");

        let secure = CookieOptions {
            secure: true,
            max_age: None,
        };
        assert_eq!(
            secure.cookie("a", "b").to_string(),
            "a=b; HttpOnly; SameSite=Lax; Secure; Path=/"
        );
        assert!(options().removal("a").to_string().contains("Max-Age=0"));
    }

    #[test]
    fn secure_follows_an_https_host_unless_overridden() {
        let mut config = crate::tests_cfg::config::test_config();
        config.server.host = "https://example.com".to_string();
        assert!(CookieOptions::from_config(&config, &Environment::Development).secure);

        config.server.host = "http://localhost".to_string();
        assert!(!CookieOptions::from_config(&config, &Environment::Development).secure);

        config.auth = Some(crate::config::Auth {
            session: Some(SessionConfig {
                secure: Some(true),
                max_age: Some(5),
                ..Default::default()
            }),
            ..Default::default()
        });
        let options = CookieOptions::from_config(&config, &Environment::Development);
        assert!(options.secure);
        assert_eq!(options.max_age, Some(5));
    }

    #[test]
    fn production_cookies_are_secure_unless_turned_off() {
        let mut config = crate::tests_cfg::config::test_config();
        for host in [
            "myapp.example.com",
            "http://example.com",
            "HTTPS://example.com",
        ] {
            config.server.host = host.to_string();
            config.auth = None;
            let options = CookieOptions::from_config(&config, &Environment::Production);
            assert!(options.secure, "{host}");

            config.auth = Some(crate::config::Auth {
                session: Some(SessionConfig {
                    secure: Some(false),
                    ..Default::default()
                }),
                ..Default::default()
            });
            let options = CookieOptions::from_config(&config, &Environment::Production);
            assert!(!options.secure, "{host}");
        }
    }

    #[test]
    fn plain_http_in_production_is_warned_about() {
        let mut config = crate::tests_cfg::config::test_config();
        let warning = |config: &Config, environment| plain_http_warning(config, &environment);
        config.server.host = "https://example.com".to_string();
        assert_eq!(warning(&config, Environment::Production), None);

        config.server.host = "http://example.com".to_string();
        assert_eq!(warning(&config, Environment::Development), None);
        let text = warning(&config, Environment::Production).unwrap();
        assert!(text.contains("auth.session.secure: false"), "{text}");

        config.auth = Some(crate::config::Auth {
            session: Some(SessionConfig {
                secure: Some(false),
                ..Default::default()
            }),
            ..Default::default()
        });
        assert_eq!(warning(&config, Environment::Production), None);
    }

    #[test]
    fn production_refuses_the_development_secret() {
        let mut config = crate::tests_cfg::config::test_config();
        assert!(key_for(&config, &Environment::Development).is_ok());
        assert!(key_for(&config, &Environment::Production).is_err());

        config.auth = Some(crate::config::Auth {
            session: Some(SessionConfig {
                secret: Some(DEV_SESSION_SECRET.to_string()),
                ..Default::default()
            }),
            ..Default::default()
        });
        assert!(key_for(&config, &Environment::Production).is_err());

        config.auth = Some(crate::config::Auth {
            session: Some(SessionConfig {
                secret: Some("a-real-production-secret-from-the-environment".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        });
        assert!(key_for(&config, &Environment::Production).is_ok());
    }

    #[tokio::test]
    async fn a_context_works_its_key_out_once_until_it_changes() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let first = kept_key(&ctx).unwrap();
        assert!(std::ptr::eq(first, kept_key(&ctx.clone()).unwrap()));

        let session = |secret: &str| {
            Some(crate::config::Auth {
                session: Some(SessionConfig {
                    secret: Some(secret.to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            })
        };
        let mut other = ctx.clone();
        other.config.auth = session("another-secret");
        assert!(key(&other).unwrap() == derive_key("another-secret"));
        assert!(kept_key(&ctx).unwrap() == first);

        // Also when the context is not shared and has a key.
        other.config.auth = session("a-third-secret");
        assert!(key(&other).unwrap() == derive_key("a-third-secret"));

        // A refusal is not kept as a key.
        other.environment = Environment::Production;
        assert!(key(&other).is_err());
        assert!(key(&other).is_err());
    }

    #[test]
    fn the_key_is_made_once_and_again_for_another_secret() {
        let config = |secret: &str| {
            let mut config = crate::tests_cfg::config::test_config();
            config.auth = Some(crate::config::Auth {
                session: Some(SessionConfig {
                    secret: Some(secret.to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            });
            config
        };
        let key = |config: &Config| key_for(config, &Environment::Production);
        let first = config("kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPuEiO");
        let second = config("Zp4Wc8Yt1Rk6Vb3Nm9Hs2Jd7Lf5Gx0QaUeIo");
        assert!(key(&first).unwrap() == derive_key("kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPuEiO"));

        let again = allocation_counter::measure(|| {
            key(&first).unwrap();
        });
        assert_eq!(again.count_total, 0);

        assert!(key(&second).unwrap() == derive_key("Zp4Wc8Yt1Rk6Vb3Nm9Hs2Jd7Lf5Gx0QaUeIo"));
        // Good for development only: what was kept does not let it through.
        let weak = config("short");
        assert!(key_for(&weak, &Environment::Development).is_ok());
        assert!(key(&weak).is_err());
        // The same secret, found in the development config as well.
        assert!(key(&first).is_ok());
        let folder = tree_fs::TreeBuilder::default()
            .add(
                "development.yaml",
                "auth:\n  session:\n    secret: kX3vQ9zR7mB2nL8wT5cY1hJ6gF4dS0aPuEiO\n",
            )
            .create()
            .unwrap();
        let mut shared = first;
        shared.development_secrets = crate::config::DevelopmentSecrets::in_folder(&folder.root);
        assert!(key(&shared).is_err());
    }

    #[test]
    fn an_encrypted_cookie_round_trips_and_hides_its_value() {
        let key = derive_key("encryption-secret");
        let jar = EncryptedCookies::from_headers(&HeaderMap::new(), key.clone(), options());
        let cookie = jar.options().cookie("token", "s3cr3t-value");
        let res = (jar.add(cookie), "ok").into_response();
        let sent = echo_cookies(&res);
        assert!(!sent
            .get(header::COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("s3cr3t-value"));

        let jar = EncryptedCookies::from_headers(&sent, key, options());
        assert_eq!(jar.get("token").unwrap().value(), "s3cr3t-value");
        let other = EncryptedCookies::from_headers(&sent, derive_key("other"), options());
        assert!(other.get("token").is_none());
    }

    /// Runs the same reads and changes on Loco's jar and axum-extra's.
    macro_rules! same_as_axum_extra {
        ($loco:ident, $theirs:ident, $headers:expr, $key:expr) => {{
            let (headers, key): (&HeaderMap, &Key) = ($headers, $key);
            let set_cookies = |res: axum::response::Response| {
                let plain = $theirs::from_headers(&echo_cookies(&res), key.clone());
                let mut sent: Vec<String> = res
                    .headers()
                    .get_all(header::SET_COOKIE)
                    .iter()
                    .map(|value| {
                        let cookie = Cookie::parse_encoded(value.to_str().unwrap()).unwrap();
                        let mut cookie = cookie.into_owned();
                        let value = plain.get(cookie.name()).map(|c| c.value().to_string());
                        cookie.set_value(value.unwrap_or_else(|| cookie.value().to_string()));
                        // A removal expires a year before the second it was made in.
                        let expires = cookie.expires().is_some();
                        cookie.set_expires(None);
                        format!("{cookie}; expires: {expires}")
                    })
                    .collect();
                sent.sort();
                sent
            };
            // Every sequence of three changes to two cookies the browser may
            // or may not hold.
            for steps in 0..216_u32 {
                let mut ours = $loco::from_headers(headers, key.clone(), options());
                let mut theirs = $theirs::from_headers(headers, key.clone());
                for step in [steps % 6, steps / 6 % 6, steps / 36] {
                    let name = ["held", "a name"][(step % 2) as usize];
                    if step < 4 {
                        let cookie = options().cookie(name, format!("new {step}; %"));
                        ours = ours.add(cookie.clone());
                        theirs = theirs.add(cookie);
                    } else {
                        ours = ours.remove(name);
                        theirs = theirs.remove(options().removal(name));
                    }
                    for name in ["held", "a name", "twice", "forged", "absent"] {
                        assert_eq!(ours.get(name), theirs.get(name), "{name} in {steps}");
                    }
                }
                let inner = set_cookies((ours.clone().into_inner(), ()).into_response());
                let expected = set_cookies((theirs, ()).into_response());
                assert_eq!(set_cookies((ours, ()).into_response()), expected, "{steps}");
                assert_eq!(inner, expected, "{steps}");
            }
        }};
    }

    /// A request with a cookie sent twice, a forged one, junk, and two
    /// `Cookie` headers.
    fn mixed_request(sent: impl Fn(&str, &str) -> String) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let first = format!(
            "junk; {}; {}; theme=dark",
            sent("twice", "one"),
            sent("held", "old value")
        );
        let second = format!(
            "{}; forged={}x; twice=unsigned;=;",
            sent("twice", "two"),
            sent("forged", "value").split_once('=').unwrap().1
        );
        for value in [first, second] {
            headers.append(header::COOKIE, HeaderValue::try_from(value).unwrap());
        }
        headers
    }

    fn pair(res: &axum::response::Response) -> String {
        let sent = echo_cookies(res);
        sent[header::COOKIE].to_str().unwrap().to_string()
    }

    #[test]
    fn a_jar_reads_and_writes_what_axum_extras_does() {
        let key = derive_key("a-secret-of-reasonable-length-for-testing");
        let signed = mixed_request(|name, value| pair(&signed_response(&key, name, value)));
        let jar = SignedCookies::from_headers(&signed, key.clone(), options());
        assert_eq!(jar.get("twice").unwrap().value(), "two");
        same_as_axum_extra!(SignedCookies, SignedCookieJar, &signed, &key);
        same_as_axum_extra!(SignedCookies, SignedCookieJar, &HeaderMap::new(), &key);

        let encrypted = mixed_request(|name, value| {
            let jar = PrivateCookieJar::new(key.clone());
            pair(&(jar.add(options().cookie(name, value)), ()).into_response())
        });
        let jar = EncryptedCookies::from_headers(&encrypted, key.clone(), options());
        assert_eq!(jar.get("twice").unwrap().value(), "two");
        same_as_axum_extra!(EncryptedCookies, PrivateCookieJar, &encrypted, &key);
    }

    #[test]
    fn only_the_cookie_asked_for_is_verified() {
        let key = derive_key("a-secret-of-reasonable-length-for-testing");
        let sent = |name: &str| pair(&signed_response(&key, name, "1"));
        let request = |others: usize| {
            let mut cookies = sent("session");
            for other in 0..others {
                cookies = format!("{}; {cookies}", sent(&format!("other{other}")));
            }
            let mut headers = HeaderMap::new();
            headers.insert(header::COOKIE, HeaderValue::try_from(cookies).unwrap());
            headers
        };
        let reads = |headers: &HeaderMap| {
            allocation_counter::measure(|| {
                let jar = SignedCookies::from_headers(headers, key.clone(), options());
                assert!(jar.get("session").is_some());
            })
            .count_total
        };
        assert_eq!(reads(&request(0)), reads(&request(20)));
    }

    #[test]
    fn the_length_of_a_sealed_value_is_known_without_it() {
        for size in 0..8 {
            let value = "é\"".repeat(size);
            assert_eq!(
                sealed_len(&value, 60).unwrap(),
                seal(&value, 60).unwrap().len()
            );
        }
    }
}
