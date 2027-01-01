//! A cookie session and `CurrentUser` extractors — Rails' `session` plus
//! Devise's `current_user`.
//!
//! The session is a small JSON map stored in one signed cookie
//! (`auth.session.cookie_name`, default `loco_session`). It is tamper-evident
//! but **readable** by the browser, so keep it to identifiers; it carries its
//! own expiry (`auth.session.max_age`, default 30 days) that the server
//! enforces regardless of what the browser does with `Max-Age`.
//!
//! ```rust
//! use loco_rs::prelude::*;
//!
//! async fn sign_in(session: Session) -> Result<impl IntoResponse> {
//!     let session = session.renew().set_user_id("42");
//!     Ok((session, format::redirect("/")?))
//! }
//!
//! async fn dashboard(CurrentUser(user_id): CurrentUser<String>) -> Result<Response> {
//!     format::text(&format!("hello {user_id}"))
//! }
//!
//! async fn sign_out(session: Session) -> Result<impl IntoResponse> {
//!     Ok((session.clear(), format::redirect("/")?))
//! }
//! ```
//!
//! Return the [`Session`] from the handler (it is [`IntoResponseParts`]) for
//! changes to reach the browser; an unchanged session writes nothing.
//!
//! # Stores
//!
//! `auth.session.store` picks where the data lives. `cookie` (the default) is
//! what is described above. `database` and `redis` keep the data on the
//! server and the cookie carries only a signed random id, so a session can be
//! ended ([`Session::clear`]) or every session of a user can be
//! ([`session_store::sign_out_everywhere`]). The code above runs unchanged on
//! any store. Server-side stores need the `auth_session` middleware, which
//! [`default_stack`](crate::controller::middleware::default_stack)
//! includes.
//!
//! On a server-side store the session lives `auth.session.ttl` (default one
//! day, sliding) and its cookie ends with the browser. [`Session::remember`]
//! on a sign-in sets a second, long-lived cookie (`auth.session.remember_for`,
//! default 14 days) that brings the session back after that, and rotates on
//! every use. Server-side stores only.
//!
//! Setting a different user id ([`set_user_id`](Session::set_user_id)) mints a
//! new session id by itself, so a session id planted before sign-in is worth
//! nothing after it.

use std::{
    borrow::Cow,
    collections::BTreeMap,
    fmt,
    sync::{Arc, OnceLock},
};

use axum::{
    extract::{FromRef, FromRequestParts, OptionalFromRequestParts, OriginalUri},
    http::{header, request::Parts, Extensions, HeaderMap},
    response::{IntoResponse, IntoResponseParts, Response, ResponseParts},
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;

use super::{
    cookies::{self, CookieOptions, Key, SignedCookies, DEFAULT_SESSION_COOKIE},
    jwt,
    session_store::{self, Op, Restored, SessionStore},
};
use crate::{
    app::AppContext,
    config::AuthStrategy,
    controller::extractor::auth::{extract_token_from_header, validate_jwt},
    validation::ModelValidationErrors,
    Error, Result,
};

/// The session key holding the signed-in user's id.
pub const USER_ID_KEY: &str = "_uid";

/// A server-side session cookie carries a signed expiry too; the server's
/// `ttl` is what ends the session, so this is just "very long".
const SERVER_SEAL_TTL: u64 = 60 * 60 * 24 * 365 * 10;

/// Browsers drop cookies over 4096 bytes (name, value and attributes); stay
/// well under so a full session is an error here, not a silent sign-out.
const MAX_COOKIE_VALUE: usize = 3800;

/// How long a flash cookie stays readable. A flash is meant for the very next
/// page; this only bounds one that is never shown.
const FLASH_SEAL_TTL: u64 = 60 * 60;

/// The flash cookie's budget, encoded. A request carries the session, flash
/// and CSRF cookies together and servers cap the `Cookie` header near 8 KB,
/// so the flash, which is meant for a few messages and one form, gets about
/// half of what a single cookie could hold.
const MAX_FLASH_VALUE: usize = 2048;

/// The name of the flash cookie that goes with the session cookie
/// `session_cookie`.
pub(crate) fn flash_cookie_name(session_cookie: &str) -> String {
    format!("{session_cookie}_flash")
}

/// Whether [`Session::flash_input`] drops the field `name`.
fn is_filtered(name: &str) -> bool {
    // The log's filter, minus the email address: a form wants that back.
    crate::logger::filter::with_current(|filter| filter.matches_without(name, "email"))
}

/// `value` without the filtered fields of every object in it, however deeply
/// nested in objects and arrays.
fn without_secrets(value: Value) -> Value {
    match value {
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .filter(|(name, _)| !is_filtered(name))
                .map(|(name, value)| (name, without_secrets(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_secrets).collect()),
        other => other,
    }
}

/// The flash cookie's value: sealed, and also
/// encrypted, so old input is unreadable by the browser too. The cookie is
/// signed on top, like every cookie in the jar.
fn encode_flash(flash: &FlashData, key: &Key, cookie: &str) -> Result<String> {
    encrypt_flash(cookies::seal(flash, FLASH_SEAL_TTL)?, key, cookie)
}

/// Reads a value written by [`encode_flash`].
pub(crate) fn decode_flash(value: &str, key: &Key, cookie: &str) -> Option<FlashData> {
    let sealed = ::cookie::CookieJar::new()
        .private(key)
        .decrypt(cookies::Cookie::new(cookie.to_string(), value.to_string()))?;
    cookies::unseal(sealed.value())
}

/// How long [`encode_flash`]'s result is: AES-256-GCM puts a nonce of 12
/// bytes and a tag of 16 around the text, and base64 pads the whole.
fn flash_len(flash: &FlashData) -> Result<usize> {
    let encrypted = cookies::sealed_len(flash, FLASH_SEAL_TTL)?.saturating_add(12 + 16);
    Ok(base64::encoded_len(encrypted, true).unwrap_or(usize::MAX))
}

fn encrypt_flash(sealed: String, key: &Key, cookie: &str) -> Result<String> {
    let mut jar = ::cookie::CookieJar::new();
    jar.private_mut(key)
        .add(cookies::Cookie::new(cookie.to_string(), sealed));
    jar.get(cookie)
        .map(|c| c.value().to_string())
        .ok_or_else(|| Error::Message("the flash cookie could not be encrypted".to_string()))
}

/// Adds the flash cookie `cookie` carrying `flash` to `jar`.
pub(crate) fn add_flash_cookie(
    jar: SignedCookies,
    flash: &FlashData,
    cookie: &str,
) -> Result<SignedCookies> {
    let value = encode_flash(flash, jar.key(), cookie)?;
    let cookie = jar
        .options()
        .clone()
        .with_max_age(None)
        .cookie(cookie, value);
    Ok(jar.add(cookie))
}

/// The flash the browser holds in the cookie `cookie`, if it verifies and has
/// not expired.
pub(crate) fn read_flash(jar: &SignedCookies, cookie: &str) -> Option<FlashData> {
    jar.get(cookie)
        .and_then(|c| decode_flash(c.value(), jar.key(), cookie))
}

/// What survives one redirect: messages (`m`), field errors (`e`) and the
/// submitted input (`i`). Kept in its own signed cookie, apart from the
/// session data, so consuming it never rewrites the session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct FlashData {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub m: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub e: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub i: BTreeMap<String, Value>,
}

impl FlashData {
    pub(crate) fn is_empty(&self) -> bool {
        self.m.is_empty() && self.e.is_empty() && self.i.is_empty()
    }
}

/// What this request flashed, put on the response when it was merged into a
/// flash the browser still held: if this response is the page that shows
/// the held flash, the `flash` middleware writes only this, so the held
/// messages are not shown a second time.
#[derive(Debug, Clone)]
pub(crate) struct FreshFlash(pub FlashData);

/// The flash a [`Session`] writes.
#[derive(Clone, Default)]
struct FlashState {
    /// What the cookie will carry: the held flash plus this request's
    /// additions. `None` until a flash method is called.
    data: Option<FlashData>,
    /// Only what this request flashed, kept when `data` holds more.
    fresh: FlashData,
    /// `data` started from a flash the browser still holds.
    seeded: bool,
    /// [`Session::clear`] (or `renew`) ran: a held flash goes with the
    /// session it was set in.
    cleared: bool,
}

/// The session. See the [module docs](self).
///
/// What `auth.session.store` selects is invisible here: the same calls work on
/// the `cookie`, `database` and `redis` stores. On a server-side store the
/// changes are written by the `auth_session` middleware (installed by the
/// default middleware stack) when the response leaves the app.
#[derive(Clone)]
pub struct Session {
    data: BTreeMap<String, Value>,
    jar: SignedCookies,
    name: Cow<'static, str>,
    max_age: u64,
    dirty: bool,
    /// Sign-in asked to be remembered ([`remember`](Self::remember)).
    remember: bool,
    server: Option<Server>,
    /// Written to its own cookie.
    flash: FlashState,
}

/// What a server-side session knows beyond the data.
#[derive(Clone)]
struct Server {
    store: Arc<SessionStore>,
    /// The live session's id.
    id: Option<String>,
    /// [`Session::clear`] was called: the sign-in ended, whatever is written
    /// afterwards, and the id is replaced (session fixation defence). Sticky.
    cleared: bool,
    /// The user id the session was loaded with; a different one rotates the id.
    loaded_uid: Option<Value>,
    /// The remember-me series this browser presented.
    series: Option<String>,
    remember_name: Cow<'static, str>,
    /// The session was re-established from a remember-me cookie.
    restored: bool,
    /// Less than half the ttl is left: extend it even if nothing changed.
    refresh: bool,
}

// Never prints ids, tokens or values: logs are not a place for them.
impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("keys", &self.data.keys().collect::<Vec<_>>())
            .field("store", &self.server.as_ref().map(|s| s.store.kind()))
            .field("dirty", &self.dirty)
            .finish_non_exhaustive()
    }
}

/// Session writes for the middleware to apply before the response is sent.
#[derive(Clone)]
pub(crate) struct Pending {
    pub store: Arc<SessionStore>,
    pub ops: Vec<Op>,
}

/// Marks a response a [`Session`] was written to.
#[derive(Clone)]
pub(crate) struct Handled;

/// Per-request state the `auth_session` middleware installs: the session is
/// loaded once per request and shared by every extractor.
#[derive(Default)]
pub(crate) struct Runtime {
    loaded: OnceLock<Session>,
}

impl Runtime {
    /// The session, when this request re-established it from a remember-me
    /// cookie (whose cookies still have to reach the browser).
    pub(crate) fn restored(&self) -> Option<Session> {
        self.loaded
            .get()
            .filter(|s| s.server.as_ref().is_some_and(|s| s.restored))
            .cloned()
    }

    /// The write that slides the expiry of a session this request only read.
    pub(crate) fn refresh(&self) -> Option<(Arc<SessionStore>, Op)> {
        let session = self.loaded.get()?;
        let server = session.server.as_ref().filter(|server| server.refresh)?;
        let id = server.id.clone()?;
        let record = server.store.record(session.data.clone());
        Some((server.store.clone(), Op::Update { id, record }))
    }
}

fn session_config(ctx: &AppContext) -> Option<&crate::config::SessionConfig> {
    ctx.config.auth.as_ref().and_then(|a| a.session.as_ref())
}

impl Session {
    /// Reads a cookie-store session from a signed jar.
    #[must_use]
    pub fn from_jar(jar: SignedCookies, name: impl Into<String>) -> Self {
        Self::named(jar, Cow::Owned(name.into()))
    }

    fn named(jar: SignedCookies, name: Cow<'static, str>) -> Self {
        let max_age = jar
            .options()
            .max_age
            .unwrap_or(cookies::DEFAULT_SESSION_MAX_AGE);
        let data = jar
            .get(&name)
            .and_then(|c| cookies::unseal::<BTreeMap<String, Value>>(c.value()))
            .unwrap_or_default();
        Self {
            data,
            jar,
            name,
            max_age,
            dirty: false,
            remember: false,
            server: None,
            flash: FlashState::default(),
        }
    }

    /// The session cookie name configured for `ctx`.
    #[must_use]
    pub fn cookie_name(ctx: &AppContext) -> String {
        Self::configured_name(ctx).into_owned()
    }

    fn configured_name(ctx: &AppContext) -> Cow<'static, str> {
        session_config(ctx)
            .and_then(|s| s.cookie_name.clone())
            .map_or(Cow::Borrowed(DEFAULT_SESSION_COOKIE), Cow::Owned)
    }

    /// The remember-me cookie name configured for `ctx`.
    #[must_use]
    pub fn remember_cookie_name(ctx: &AppContext) -> String {
        Self::configured_remember_name(ctx).into_owned()
    }

    fn configured_remember_name(ctx: &AppContext) -> Cow<'static, str> {
        session_config(ctx)
            .and_then(|s| s.remember_cookie_name.clone())
            .map_or(
                Cow::Borrowed(session_store::DEFAULT_REMEMBER_COOKIE),
                Cow::Owned,
            )
    }

    /// The session for a request, outside an extractor.
    ///
    /// On a server-side store this reads the store (once per request), and may
    /// re-establish the session from a remember-me cookie.
    ///
    /// # Errors
    ///
    /// When the cookie key is unavailable (see [`cookies::key`]), or the
    /// server-side store cannot be reached or the `auth_session` middleware is
    /// not installed.
    pub async fn from_parts(parts: &Parts, ctx: &AppContext) -> Result<Self> {
        match Self::runtime(parts, ctx)? {
            Some(runtime) => Self::shared(runtime, parts, ctx).await.cloned(),
            None => Self::from_cookie(parts, ctx),
        }
    }

    /// The signed-in user's id, without a copy of the session.
    async fn signed_in_id(parts: &Parts, ctx: &AppContext) -> Result<Option<String>> {
        Ok(match Self::runtime(parts, ctx)? {
            Some(runtime) => Self::shared(runtime, parts, ctx).await?.user_id(),
            None => Self::from_cookie(parts, ctx)?.user_id(),
        })
    }

    fn jar(parts: &Parts, ctx: &AppContext) -> Result<SignedCookies> {
        Ok(SignedCookies::from_headers(
            &parts.headers,
            cookies::key(ctx)?,
            CookieOptions::from_config(&ctx.config, &ctx.environment),
        ))
    }

    fn from_cookie(parts: &Parts, ctx: &AppContext) -> Result<Self> {
        Ok(Self::named(
            Self::jar(parts, ctx)?,
            Self::configured_name(ctx),
        ))
    }

    /// Where this request keeps its session, on a server-side store.
    fn runtime<'a>(parts: &'a Parts, ctx: &AppContext) -> Result<Option<&'a Runtime>> {
        if !session_config(ctx).is_some_and(|s| s.store.is_server_side()) {
            return Ok(None);
        }
        let runtime = parts.extensions.get::<Arc<Runtime>>().ok_or_else(|| {
            Error::Message(
                "auth.session.store is server-side, but the `auth_session` middleware is not \
                 installed. It is part of the default middleware stack; keep it in \
                 `Hooks::middleware`."
                    .to_string(),
            )
        })?;
        Ok(Some(runtime))
    }

    /// The session every extractor of this request reads.
    async fn shared<'a>(runtime: &'a Runtime, parts: &Parts, ctx: &AppContext) -> Result<&'a Self> {
        if let Some(session) = runtime.loaded.get() {
            return Ok(session);
        }
        let session =
            Self::load_server(ctx, Self::jar(parts, ctx)?, Self::configured_name(ctx)).await?;
        Ok(runtime.loaded.get_or_init(|| session))
    }

    async fn load_server(
        ctx: &AppContext,
        jar: SignedCookies,
        name: Cow<'static, str>,
    ) -> Result<Self> {
        let store = session_store::of(ctx).await?;
        let options = jar.options().clone().with_max_age(None);
        let max_age = options.max_age.unwrap_or(cookies::DEFAULT_SESSION_MAX_AGE);
        let remember_name = Self::configured_remember_name(ctx);
        let mut jar = jar;

        let mut id = None;
        let mut data = BTreeMap::new();
        let mut refresh = false;
        if let Some(presented) = jar
            .get(&name)
            .and_then(|c| cookies::unseal::<String>(c.value()))
            && let Some(record) = store.load(&presented).await?
        {
            refresh =
                record.expires_at - session_store::now() < session_store::to_i64(store.ttl()) / 2;
            data = record.data;
            id = Some(presented);
        }

        let presented = jar
            .get(&remember_name)
            .and_then(|c| cookies::unseal::<String>(c.value()))
            .and_then(|v| {
                v.split_once('.')
                    .map(|(series, token)| (series.to_string(), token.to_string()))
            });
        let mut series = None;
        let mut restored = false;
        if let Some((presented_series, token)) = presented {
            if id.is_some() {
                series = Some(presented_series);
            } else {
                match store.restore(&presented_series, &token).await? {
                    Restored::Ok {
                        user,
                        token,
                        expires_at,
                    } => {
                        let new_id = session_store::random_token();
                        let record = store.record(BTreeMap::from([(
                            USER_ID_KEY.to_string(),
                            Value::String(user),
                        )]));
                        // Stored only while the series still exists, so a
                        // revoke that raced this restore wins.
                        if store
                            .insert_restored(&new_id, &record, &presented_series)
                            .await?
                        {
                            data = record.data;
                            jar = jar.add(
                                options.cookie(&*name, cookies::seal(&new_id, SERVER_SEAL_TTL)?),
                            );
                            if let Some(token) = token {
                                // The series keeps its sign-in's lifetime:
                                // the cookie lasts what is left of it.
                                let left =
                                    u64::try_from((expires_at - session_store::now()).max(1))
                                        .unwrap_or(1);
                                let value = format!("{presented_series}.{token}");
                                jar = jar.add(
                                    options
                                        .clone()
                                        .with_max_age(Some(left))
                                        .cookie(&*remember_name, cookies::seal(&value, left)?),
                                );
                            }
                            id = Some(new_id);
                            series = Some(presented_series);
                            restored = true;
                        } else {
                            jar = jar.remove(&remember_name);
                        }
                    }
                    Restored::Rejected => jar = jar.remove(&remember_name),
                }
            }
        }

        let loaded_uid = data.get(USER_ID_KEY).cloned();
        Ok(Self {
            data,
            jar,
            name,
            max_age,
            dirty: false,
            remember: false,
            server: Some(Server {
                store,
                id,
                cleared: false,
                loaded_uid,
                series,
                remember_name,
                restored,
                refresh,
            }),
            flash: FlashState::default(),
        })
    }

    /// The value at `key`, if present and of type `T`.
    #[must_use]
    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        self.data.get(key).and_then(|v| T::deserialize(v).ok())
    }

    /// Stores `value` at `key`.
    ///
    /// # Errors
    ///
    /// When `value` does not serialize, or (cookie store) the session would no
    /// longer fit in a cookie.
    pub fn insert<T: Serialize>(mut self, key: impl Into<String>, value: &T) -> Result<Self> {
        self.data.insert(key.into(), serde_json::to_value(value)?);
        if self.server.is_none() {
            let size = cookies::sealed_len(&self.data, self.max_age)?;
            if size > MAX_COOKIE_VALUE {
                return Err(Error::Message(format!(
                    "session is {size} bytes encoded, over the {MAX_COOKIE_VALUE} that fit in a \
                     cookie; store an id and keep the data server-side"
                )));
            }
        }
        self.touch();
        Ok(self)
    }

    /// Removes `key`.
    #[must_use]
    pub fn remove(mut self, key: &str) -> Self {
        self.dirty |= self.data.remove(key).is_some();
        self
    }

    /// Ends the session: empties it and deletes its cookie. On a server-side
    /// store the stored session, and this browser's remember-me token, are
    /// deleted too.
    ///
    /// A flash not yet shown (old input included) ends with it, as does one
    /// flashed earlier in this request; flash after `clear()` for a message
    /// on the next page (`session.clear().flash("notice", "Signed out")`).
    #[must_use]
    pub fn clear(mut self) -> Self {
        self.data.clear();
        self.dirty = true;
        self.flash = FlashState {
            cleared: true,
            ..FlashState::default()
        };
        if let Some(server) = &mut self.server {
            server.cleared = true;
        }
        self
    }

    /// Empties the session so a sign-in starts from a fresh one rather than
    /// one an attacker may have planted (session fixation). Call before
    /// [`set_user_id`](Self::set_user_id). On a server-side store the next
    /// save also issues a new session id and deletes the old one.
    #[must_use]
    pub fn renew(self) -> Self {
        self.clear()
    }

    /// The signed-in user's id.
    #[must_use]
    pub fn user_id(&self) -> Option<String> {
        self.get(USER_ID_KEY)
    }

    /// Signs `id` in.
    #[must_use]
    pub fn set_user_id(mut self, id: impl Into<String>) -> Self {
        self.data
            .insert(USER_ID_KEY.to_string(), Value::String(id.into()));
        self.touch();
        self
    }

    /// Remember this sign-in across browser restarts, Devise's `remember_me`:
    /// a long-lived cookie (`auth.session.remember_for`, default 14 days)
    /// signs the user back in once the session itself has expired. Call it
    /// together with [`set_user_id`](Self::set_user_id), only when the user
    /// asked for it.
    ///
    /// Needs a server-side store.
    ///
    /// # Errors
    ///
    /// With `auth.session.store: cookie`, which cannot hold the token's
    /// server-side half. Decide before sending a response, not after.
    pub fn remember(mut self) -> Result<Self> {
        if self.server.is_none() {
            return Err(Error::Message(
                "Session::remember needs a server-side session store: set auth.session.store to \
                 `database` or `redis`"
                    .to_string(),
            ));
        }
        self.remember = true;
        self.touch();
        Ok(self)
    }

    /// Whether the session holds no values.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Carries `msg` across the next redirect under `key` (`"notice"`,
    /// `"alert"`, ...), Rails' `flash[:notice] = ...`. The next HTML page
    /// shows it with the `flash()` Tera function, or a handler reads it with
    /// the [`Flash`] extractor; it is shown once. Return the session from the
    /// handler.
    ///
    /// Flash data lives in its own signed cookie (encrypted too with the
    /// `auth` feature), so it works the same on every
    /// session store and never rewrites a stored session. It holds about
    /// 2 KB: a few messages and one form's input.
    ///
    /// # Errors
    ///
    /// When the flash data would no longer fit in a cookie.
    pub fn flash(mut self, key: &str, msg: impl Into<String>) -> Result<Self> {
        let msg = msg.into();
        self.flash_mut();
        if self.flash.seeded {
            self.flash.fresh.m.insert(key.to_string(), msg.clone());
        }
        self.flash_mut().m.insert(key.to_string(), msg);
        self.check_flash_size("flash")?;
        Ok(self)
    }

    /// Carries validation errors across the next redirect, read in templates
    /// with `field_errors(name="title")`. Each message is the error's
    /// `message`, or its `code` when it has none. Replaces errors flashed
    /// earlier.
    ///
    /// # Errors
    ///
    /// When the flash data would no longer fit in a cookie.
    pub fn flash_errors(mut self, errors: &ModelValidationErrors) -> Result<Self> {
        let messages = errors.messages();
        self.flash_mut();
        if self.flash.seeded {
            self.flash.fresh.e.clone_from(&messages);
        }
        self.flash_mut().e = messages;
        self.check_flash_size("flash_errors")?;
        Ok(self)
    }

    /// Carries the submitted form across the next redirect, read in
    /// templates with `old(name="title")`. `input` must serialize to an
    /// object. Secrets are dropped, never echoed back: like Rails'
    /// `filter_parameters`, any field whose name contains `passw`, `secret`,
    /// `token`, `_key`, `crypt`, `salt`, `certificate`, `otp`, `ssn`, `cvv`,
    /// `cvc`, `card_number` or `apikey` (in any case), in nested objects and arrays
    /// too. Replaces input flashed earlier.
    ///
    /// # Errors
    ///
    /// When `input` is not an object, or is too large for a cookie.
    pub fn flash_input<T: Serialize>(mut self, input: &T) -> Result<Self> {
        let Value::Object(fields) = serde_json::to_value(input)? else {
            return Err(Error::Message(
                "flash_input needs something that serializes to an object, such as the form \
                 params struct"
                    .to_string(),
            ));
        };
        let fields: BTreeMap<String, Value> = fields
            .into_iter()
            .filter(|(name, _)| !is_filtered(name))
            .map(|(name, value)| (name, without_secrets(value)))
            .collect();
        self.flash_mut();
        if self.flash.seeded {
            self.flash.fresh.i.clone_from(&fields);
        }
        self.flash_mut().i = fields;
        self.check_flash_size("flash_input")?;
        Ok(self)
    }

    /// The flash being written, starting from one the browser still holds
    /// (one no page has shown yet, carried through a redirect chain) unless
    /// the session was cleared.
    fn flash_mut(&mut self) -> &mut FlashData {
        if self.flash.data.is_none() {
            let held = if self.flash.cleared {
                None
            } else {
                read_flash(&self.jar, &flash_cookie_name(&self.name))
            };
            self.flash.seeded = held.as_ref().is_some_and(|held| !held.is_empty());
            self.flash.data = Some(held.unwrap_or_default());
        }
        self.flash.data.get_or_insert_default()
    }

    fn check_flash_size(&self, method: &str) -> Result<()> {
        let Some(flash) = &self.flash.data else {
            return Ok(());
        };
        let size = flash_len(flash)?;
        if size > MAX_FLASH_VALUE {
            return Err(Error::Message(format!(
                "{method} is too large for the flash cookie ({size} bytes encoded, over its \
                 {MAX_FLASH_VALUE}); redirect with fewer or shorter fields"
            )));
        }
        Ok(())
    }

    fn touch(&mut self) {
        self.dirty = true;
    }

    /// Hands back the signed jar, with this session's changes written to it.
    ///
    /// # Errors
    ///
    /// When the session does not serialize, or it lives in a server-side
    /// store, where changes also need the store: return the [`Session`] from
    /// the handler instead.
    pub fn into_jar(self) -> Result<SignedCookies> {
        let (jar, pending) = self.finalize()?;
        if pending.is_some() {
            return Err(Error::Message(
                "a server-side session has to be returned from the handler, not turned into a \
                 jar"
                .to_string(),
            ));
        }
        Ok(jar)
    }

    /// Adds the flash cookie to the jar when there is a flash to carry, and
    /// removes the one the browser holds when the session was cleared.
    fn with_flash(jar: SignedCookies, flash: FlashState, name: &str) -> Result<SignedCookies> {
        let cookie = flash_cookie_name(name);
        match flash.data {
            Some(data) if !data.is_empty() => add_flash_cookie(jar, &data, &cookie),
            _ if flash.cleared && jar.get(&cookie).is_some() => Ok(jar.remove(&cookie)),
            _ => Ok(jar),
        }
    }

    /// The cookies for a session kept entirely in a signed cookie.
    fn cookie_only(
        jar: SignedCookies,
        data: &BTreeMap<String, Value>,
        name: &str,
        max_age: u64,
        dirty: bool,
    ) -> Result<(SignedCookies, Option<Pending>)> {
        if !dirty {
            return Ok((jar, None));
        }
        if data.is_empty() {
            return Ok((jar.remove(name), None));
        }
        let value = cookies::seal(data, max_age)?;
        let cookie = jar.options().cookie(name, value);
        Ok((jar.add(cookie), None))
    }

    /// [`finalize`](Self::finalize), with what the session middleware reads
    /// off the response.
    fn finish(mut self) -> Result<(SignedCookies, Option<Pending>, Extensions)> {
        let mut marks = Extensions::new();
        if self.server.is_some() {
            marks.insert(Handled);
        }
        if self.flash.seeded {
            marks.insert(FreshFlash(std::mem::take(&mut self.flash.fresh)));
        }
        let (jar, pending) = self.finalize()?;
        Ok((jar, pending, marks))
    }

    /// What this session adds to a response: its cookies, and the extensions
    /// the session middleware reads. For the response builders.
    pub(crate) fn into_head(self) -> Result<(HeaderMap, Extensions)> {
        let (jar, pending, mut extensions) = self.finish()?;
        if let Some(pending) = pending {
            extensions.insert(pending);
        }
        // An empty body brings no headers of its own.
        let (parts, _) = (jar, ()).into_response().into_parts();
        Ok((parts.headers, extensions))
    }

    /// The cookies to send and the store writes to make.
    fn finalize(self) -> Result<(SignedCookies, Option<Pending>)> {
        let Self {
            data,
            jar,
            name,
            max_age,
            dirty,
            remember,
            server,
            flash,
        } = self;
        let jar = Self::with_flash(jar, flash, &name)?;
        let Some(server) = server else {
            return Self::cookie_only(jar, &data, &name, max_age, dirty);
        };
        if !dirty {
            return Ok((jar, None));
        }

        let store = server.store;
        let mut jar = jar;
        // Remember-me removals go first, then the session, then additions: a
        // failure part-way never leaves a live remember series behind a
        // session that was meant to end.
        let mut before = Vec::new();
        let mut after = Vec::new();

        if data.is_empty() {
            if let Some(id) = server.id {
                after.push(Op::Delete { id });
            }
            jar = jar.remove(&name);
            if let Some(series) = server.series {
                before.push(Op::RememberDelete { series });
                jar = jar.remove(&server.remember_name);
            }
            before.extend(after);
            return Ok((jar, Some(Pending { store, ops: before })));
        }

        // A different user id gets a new session id even if the app forgot
        // `renew()`: whoever planted the old id must not inherit the sign-in.
        let changed_user =
            server.id.is_some() && data.get(USER_ID_KEY) != server.loaded_uid.as_ref();
        let rotating = server.cleared || changed_user;

        // The remember series belongs to the sign-in that asked for it. When
        // the id rotates or the session was cleared, that sign-in is over.
        let mut series = server.series;
        if (rotating || server.cleared || remember)
            && let Some(old) = series.take()
        {
            before.push(Op::RememberDelete { series: old });
            if !remember {
                jar = jar.remove(&server.remember_name);
            }
        }

        let mut ops = Vec::new();
        let (id, fresh) = match server.id {
            Some(id) if !rotating => (id, false),
            old => {
                if let Some(old) = old {
                    ops.push(Op::Delete { id: old });
                }
                (session_store::random_token(), true)
            }
        };
        let cookie = jar
            .options()
            .clone()
            .with_max_age(None)
            .cookie(&*name, cookies::seal(&id, SERVER_SEAL_TTL)?);
        jar = jar.add(cookie);
        let record = store.record(data);

        if remember {
            let user = record.user.as_deref().ok_or_else(|| {
                Error::Message("Session::remember needs a signed-in user".to_string())
            })?;
            let (put, value) = store.new_remember(user);
            after.push(put);
            let cookie = jar
                .options()
                .clone()
                .with_max_age(Some(store.remember_for()))
                .cookie(
                    &*server.remember_name,
                    cookies::seal(&value, store.remember_for())?,
                );
            jar = jar.add(cookie);
        }
        ops.push(if fresh {
            Op::Insert { id, record }
        } else {
            Op::Update { id, record }
        });
        before.extend(ops);
        before.extend(after);
        Ok((jar, Some(Pending { store, ops: before })))
    }

    /// Applies a change to the jar this session writes (e.g. removing a
    /// cookie of your own in the same response).
    #[must_use]
    pub fn map_jar(mut self, f: impl FnOnce(SignedCookies) -> SignedCookies) -> Self {
        self.jar = f(self.jar);
        self
    }
}

impl<S> FromRequestParts<S> for Session
where
    AppContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Self::from_parts(parts, &AppContext::from_ref(state)).await
    }
}

impl IntoResponseParts for Session {
    type Error = Response;

    fn into_response_parts(self, res: ResponseParts) -> Result<ResponseParts, Self::Error> {
        match self.finish() {
            Ok((jar, pending, marks)) => {
                let mut res = jar
                    .into_response_parts(res)
                    .map_err(|never| match never {})?;
                res.extensions_mut().extend(marks);
                if let Some(mut pending) = pending {
                    if let Some(earlier) = res.extensions_mut().remove::<Pending>() {
                        pending.ops.splice(0..0, earlier.ops);
                    }
                    res.extensions_mut().insert(pending);
                }
                Ok(res)
            }
            Err(err) => Err(err.into_response()),
        }
    }
}

/// The flash a previous request left for this one: messages, field errors and
/// old input. See [`Session::flash`].
///
/// Needs the `flash` middleware (part of the default stack, active when
/// `auth.session` is configured); without it, or with nothing flashed, it is
/// empty. Templates use the `flash()`, `old()` and `field_errors()` Tera
/// functions instead and need no extractor.
///
/// ```rust,no_run
/// # use loco_rs::prelude::*;
/// async fn show(flash: Flash) -> Result<Response> {
///     format::text(flash.get("notice").unwrap_or("no news"))
/// }
/// ```
#[derive(Debug, Clone, Default)]
pub struct Flash {
    data: Arc<FlashData>,
}

impl Flash {
    pub(crate) const fn new(data: Arc<FlashData>) -> Self {
        Self { data }
    }

    /// The message flashed under `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.data.m.get(key).map(String::as_str)
    }

    /// Every flashed message as `(key, message)`, ordered by key.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.data.m.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// The validation messages flashed for `field`.
    #[must_use]
    pub fn errors(&self, field: &str) -> &[String] {
        self.data.e.get(field).map_or(&[], Vec::as_slice)
    }

    /// The submitted value of `field`, as flashed by [`Session::flash_input`].
    #[must_use]
    pub fn old(&self, field: &str) -> Option<&Value> {
        self.data.i.get(field)
    }

    /// Whether nothing was flashed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Flash {
    type Rejection = std::convert::Infallible;

    // The trait method is `async`; nothing here awaits.
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(parts
            .extensions
            .get::<Arc<FlashData>>()
            .cloned()
            .map(Self::new)
            .unwrap_or_default())
    }
}

/// How [`CurrentUser`] loads the signed-in user from the id in the session.
///
/// ```rust,ignore (needs an app)
/// use loco_rs::prelude::*;
///
/// use super::session::Session;
///
/// #[async_trait]
/// impl SessionUser for User {
///     async fn find_by_session_id(_ctx: &AppContext, token: &str) -> Result<Option<Self>> {
///         let Some(session) = Session::find_by(Session::token.eq(token)).await? else {
///             return Ok(None);
///         };
///         Ok(Some(Self::find(session.user_id).await?))
///     }
/// }
/// ```
///
/// Returning `Ok(None)` (a deleted user, a stale id) treats the request as
/// signed out. Use a stable, non-guessable id such as a `pid`, not a
/// sequential primary key, so a leaked secret is the only way to forge one.
#[async_trait::async_trait]
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not implement `SessionUser`",
    label = "the session user type must implement `SessionUser`",
    note = "implement `find_by_session_id` on your user model, returning `Ok(None)` for a missing user (see the example on `SessionUser` and `recipes/auth.md`)"
)]
pub trait SessionUser: Clone + Send + Sync + Sized + 'static {
    /// Loads the user whose session id is `id`.
    async fn find_by_session_id(ctx: &AppContext, id: &str) -> Result<Option<Self>>;

    /// Loads the user a JSON web token names (`auth.strategies: [jwt]`). The
    /// default takes the token's `pid` as the session id.
    async fn find_by_claims(ctx: &AppContext, claims: &jwt::UserClaims) -> Result<Option<Self>> {
        Self::find_by_session_id(ctx, &claims.pid).await
    }

    /// Loads the user an API key belongs to (`auth.strategies: [api_key]`).
    /// The default knows no keys.
    async fn find_by_api_key(_ctx: &AppContext, _key: &str) -> Result<Option<Self>> {
        Ok(None)
    }

    /// The response [`CurrentUser`] rejects a signed-out request with, like
    /// Devise's failure app. The default, [`signed_out`], redirects
    /// navigational requests to `auth.session.sign_in_path` and answers the
    /// rest `401`. Override it to render a page, answer JSON in your own
    /// shape, or pick the sign-in page by path:
    ///
    /// ```rust,ignore (needs an app)
    /// async fn on_signed_out(ctx: &AppContext, parts: &Parts) -> Response {
    ///     if parts.uri.path().starts_with("/admin") {
    ///         return Redirect::to("/admin/sign_in").into_response();
    ///     }
    ///     session::signed_out(parts, ctx)
    /// }
    /// ```
    async fn on_signed_out(ctx: &AppContext, parts: &Parts) -> Response {
        signed_out(parts, ctx)
    }
}

/// The id itself — for apps that need only "who", not a loaded model.
#[async_trait::async_trait]
impl SessionUser for String {
    async fn find_by_session_id(_ctx: &AppContext, id: &str) -> Result<Option<Self>> {
        Ok(Some(id.to_string()))
    }
}

/// The signed-in user; rejects signed-out requests.
///
/// A signed-out request is answered by [`SessionUser::on_signed_out`]. By
/// default a browser request (one whose `Accept` is in
/// `auth.session.navigational_formats`, default `[html]`) is redirected to
/// `auth.session.sign_in_path?return_to=<path>` when that is configured;
/// anything else gets `401`. Take [`MaybeCurrentUser`] or
/// `Option<CurrentUser<U>>` for pages that serve both.
#[derive(Debug, Clone)]
pub struct CurrentUser<U>(pub U);

/// The signed-in user, or `None`. Never rejects for being signed out.
#[derive(Debug, Clone)]
pub struct MaybeCurrentUser<U>(pub Option<U>);

/// Request-scoped cache so several extractors share one lookup.
#[derive(Clone)]
struct Loaded<U>(Option<U>);

/// `auth.strategies`, in order: the session cookie alone when not set.
fn strategies(ctx: &AppContext) -> &[AuthStrategy] {
    ctx.config
        .auth
        .as_ref()
        .and_then(|auth| auth.strategies.as_deref())
        .unwrap_or(&[AuthStrategy::Session])
}

pub(crate) async fn load<U: SessionUser>(parts: &mut Parts, ctx: &AppContext) -> Result<Option<U>> {
    if let Some(Loaded(user)) = parts.extensions.get::<Loaded<U>>() {
        return Ok(user.clone());
    }
    let mut user = None;
    for strategy in strategies(ctx) {
        user = by_strategy(*strategy, parts, ctx).await?;
        if user.is_some() {
            break;
        }
    }
    parts.extensions.insert(Loaded(user.clone()));
    Ok(user)
}

/// The user one of `auth.strategies` finds. A credential that is missing or
/// not valid finds none, so the next strategy gets its turn.
async fn by_strategy<U: SessionUser>(
    strategy: AuthStrategy,
    parts: &Parts,
    ctx: &AppContext,
) -> Result<Option<U>> {
    match strategy {
        AuthStrategy::Session => match Session::signed_in_id(parts, ctx).await? {
            Some(id) => U::find_by_session_id(ctx, &id).await,
            None => Ok(None),
        },
        AuthStrategy::Jwt => match validate_jwt(ctx, parts) {
            Ok(claims) => U::find_by_claims(ctx, &claims).await,
            Err(Error::Unauthorized(_)) => Ok(None),
            Err(err) => Err(err),
        },
        AuthStrategy::ApiKey => match extract_token_from_header(&parts.headers) {
            Ok(key) => U::find_by_api_key(ctx, &key).await,
            Err(_) => Ok(None),
        },
    }
}

/// The id this request is signed in with. Rails' `Current.session`.
///
/// It is what [`SessionUser::find_by_session_id`] was given, whether the
/// session cookie or a token carried it. For ending the session on sign-out:
///
/// ```rust,ignore (needs an app)
/// pub async fn destroy(SessionId(token): SessionId) -> Result<Response> {
///     Session::end(&token).await?;
///     format::render().status(StatusCode::NO_CONTENT).empty()
/// }
/// ```
///
/// It says nothing about whether the session is still good: take
/// [`CurrentUser`] for who is signed in. A request with neither gets `401`.
#[derive(Debug, Clone)]
pub struct SessionId(pub String);

impl<S> FromRequestParts<S> for SessionId
where
    AppContext: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let ctx = AppContext::from_ref(state);
        for strategy in strategies(&ctx) {
            let id = match strategy {
                AuthStrategy::Session => Session::signed_in_id(parts, &ctx).await?,
                AuthStrategy::Jwt => match validate_jwt(&ctx, parts) {
                    Ok(claims) => Some(claims.pid),
                    Err(Error::Unauthorized(_)) => None,
                    Err(err) => return Err(err),
                },
                AuthStrategy::ApiKey => None,
            };
            if let Some(id) = id {
                return Ok(Self(id));
            }
        }
        Err(Error::Unauthorized("sign in required".to_string()))
    }
}

/// The default query parameter carrying the path back to the page that
/// asked for sign-in.
pub const DEFAULT_RETURN_TO_PARAM: &str = "return_to";

/// The query parameter [`signed_out`] puts the original path in:
/// `auth.session.return_to_param`, default `return_to`.
#[must_use]
pub fn return_to_param(ctx: &AppContext) -> &str {
    session_config(ctx)
        .and_then(|s| s.return_to_param.as_deref())
        .unwrap_or(DEFAULT_RETURN_TO_PARAM)
}

const MAX_RETURN_TO: usize = 2048;

/// `value` if it is a path on this site, else `None`.
///
/// Accepts only absolute paths. Rejects `//evil.example` and `/\evil.example`
/// (both protocol-relative to browsers), any backslash, control characters,
/// and anything with a scheme — so a crafted sign-in link cannot bounce the
/// user to another site after they authenticate (open redirect).
///
/// The path comes back as it was given; `format::redirect` percent-encodes
/// what a header cannot hold.
#[must_use]
pub fn safe_return_to(value: &str) -> Option<String> {
    let ok = value.starts_with('/')
        && !value.starts_with("//")
        && value.len() <= MAX_RETURN_TO
        && !value.contains('\\')
        && !value.chars().any(char::is_control);
    ok.then(|| value.to_string())
}

/// Whether a signed-out request is redirected to sign in.
///
/// True when its `Accept` names one of `auth.session.navigational_formats`
/// (default `[html]`); other requests get `401`. Devise's
/// `is_navigational_format?`.
#[must_use]
pub fn is_navigational(parts: &Parts, ctx: &AppContext) -> bool {
    let accept = parts
        .headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .map(str::to_ascii_lowercase);
    session_config(ctx)
        .and_then(|s| s.navigational_formats.as_deref())
        .map_or_else(
            || accepts(accept.as_deref(), "html"),
            |formats| formats.iter().any(|f| accepts(accept.as_deref(), f)),
        )
}

/// Whether an `Accept` header value asks for `format`: a short name (`html`,
/// `turbo_stream`, `json`, `xml`), a media type, `*/*` (a missing `Accept`,
/// or one that takes anything), or `any` (every request, whatever it
/// accepts).
fn accepts(accept: Option<&str>, format: &str) -> bool {
    let format = format.trim().to_ascii_lowercase();
    let mimes: &[&str] = match format.as_str() {
        "any" => return true,
        "*/*" | "*" => {
            return accept.is_none_or(|a| a.trim().is_empty() || a.contains("*/*"));
        }
        "html" => &["text/html", "application/xhtml+xml"],
        "turbo_stream" => &["text/vnd.turbo-stream.html"],
        "json" => &["application/json"],
        "xml" => &["application/xml", "text/xml"],
        other => &[other],
    };
    accept.is_some_and(|accept| {
        accept
            .split(',')
            .filter_map(|part| part.split(';').next())
            .any(|candidate| mimes.contains(&candidate.trim()))
    })
}

/// The answer to a signed-out request, like Devise's failure app.
///
/// A navigational request (see [`is_navigational`]) is sent to
/// `auth.session.sign_in_path?return_to=<original path>` when that is set;
/// anything else gets `401`. The default of [`SessionUser::on_signed_out`].
///
/// The original path is the full one the client asked for, read from
/// [`OriginalUri`], so a handler under a nested router returns to
/// `/admin/settings`, not `/settings`. Its `/` are kept as they are.
#[must_use]
pub fn signed_out(parts: &Parts, ctx: &AppContext) -> Response {
    let sign_in_path = session_config(ctx).and_then(|s| s.sign_in_path.as_deref());
    match sign_in_path {
        Some(path) if is_navigational(parts, ctx) => {
            let uri = parts
                .extensions
                .get::<OriginalUri>()
                .map_or(&parts.uri, |o| &o.0);
            let here = uri.path_and_query().map_or("/", |p| p.as_str());
            let sep = if path.contains('?') { '&' } else { '?' };
            let location = format!(
                "{path}{sep}{}={}",
                encode(return_to_param(ctx)),
                encode_return_to(here)
            );
            crate::controller::format::redirect(&location).into_response()
        }
        _ => Error::Unauthorized("sign in required".to_string()).into_response(),
    }
}

/// The cookies of a fresh session signed in as `user_id`.
///
/// Made outside any request: what a test sends to act as that user without
/// going through a sign-in form or provider. On a server-side store the
/// session is written to the store first. Tests use it through
/// `loco_rs::testing::session::sign_in` (feature `testing`), Devise's
/// `sign_in user`.
///
/// # Errors
///
/// When the cookie key is unavailable (see [`cookies::key`]) or the
/// server-side store cannot be written.
pub async fn sign_in_cookies(
    ctx: &AppContext,
    user_id: impl Into<String> + Send,
) -> Result<Vec<cookie::Cookie<'static>>> {
    let (mut parts, ()) = axum::http::Request::new(()).into_parts();
    parts.extensions.insert(Arc::new(Runtime::default()));
    let session = Session::from_parts(&parts, ctx)
        .await?
        .renew()
        .set_user_id(user_id);
    let (jar, pending) = session.finalize()?;
    if let Some(Pending { store, ops }) = pending {
        store.apply(ops).await?;
    }
    let response = (jar, ()).into_response();
    Ok(response
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .filter_map(|v| cookie::Cookie::parse(v.to_string()).ok())
        .filter(|c| !c.value().is_empty())
        .collect())
}

/// Percent-encodes `value` for a query string.
#[must_use]
pub fn encode(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

/// [`encode`], but keeping `/`, which a query value may hold as is: the
/// return address stays readable (`?return_to=/orgs/acme`). `%2F` in the
/// output can only come from a `/`, since a literal `%` is written `%25`.
fn encode_return_to(path: &str) -> String {
    encode(path).replace("%2F", "/")
}

impl<S, U> FromRequestParts<S> for CurrentUser<U>
where
    AppContext: FromRef<S>,
    S: Send + Sync,
    U: SessionUser,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let ctx = AppContext::from_ref(state);
        match load::<U>(parts, &ctx).await {
            Ok(Some(user)) => Ok(Self(user)),
            Ok(None) => Err(U::on_signed_out(&ctx, parts).await),
            Err(err) => Err(err.into_response()),
        }
    }
}

impl<S, U> OptionalFromRequestParts<S> for CurrentUser<U>
where
    AppContext: FromRef<S>,
    S: Send + Sync,
    U: SessionUser,
{
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &S,
    ) -> Result<Option<Self>, Self::Rejection> {
        let ctx = AppContext::from_ref(state);
        load::<U>(parts, &ctx)
            .await
            .map(|u| u.map(Self))
            .map_err(IntoResponse::into_response)
    }
}

impl<S, U> FromRequestParts<S> for MaybeCurrentUser<U>
where
    AppContext: FromRef<S>,
    S: Send + Sync,
    U: SessionUser,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let ctx = AppContext::from_ref(state);
        load::<U>(parts, &ctx)
            .await
            .map(Self)
            .map_err(IntoResponse::into_response)
    }
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::StatusCode,
        http::{HeaderMap, HeaderValue, Request},
    };

    use super::*;
    use crate::auth::cookies::{derive_key, tests::echo_cookies};

    fn opts() -> CookieOptions {
        CookieOptions {
            secure: false,
            max_age: Some(3600),
        }
    }

    fn session(headers: &HeaderMap) -> Session {
        Session::from_jar(
            SignedCookies::from_headers(headers, derive_key("session-test-secret"), opts()),
            "s",
        )
    }

    fn respond(session: Session) -> Response {
        (session, "ok").into_response()
    }

    #[test]
    fn values_survive_a_round_trip() {
        let res = respond(
            session(&HeaderMap::new())
                .insert("cart", &vec![1, 2])
                .unwrap()
                .set_user_id("u-1"),
        );
        let back = session(&echo_cookies(&res));
        assert_eq!(back.get::<Vec<i32>>("cart"), Some(vec![1, 2]));
        assert_eq!(back.user_id().as_deref(), Some("u-1"));
        assert_eq!(back.get::<String>("cart"), None, "wrong type reads as None");
    }

    #[test]
    fn an_unchanged_session_sets_no_cookie() {
        let res = respond(session(&HeaderMap::new()));
        assert!(res.headers().get(header::SET_COOKIE).is_none());
    }

    #[test]
    fn clear_deletes_the_cookie() {
        let res = respond(session(&HeaderMap::new()).set_user_id("u-1"));
        let res = respond(session(&echo_cookies(&res)).clear());
        let set = res
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap();
        assert!(set.starts_with("s=;"), "{set}");
        assert!(set.contains("Max-Age=0"), "{set}");
    }

    #[test]
    fn renew_drops_planted_values() {
        let res = respond(session(&HeaderMap::new()).insert("planted", &1).unwrap());
        let renewed = session(&echo_cookies(&res)).renew().set_user_id("u-1");
        assert_eq!(renewed.get::<i32>("planted"), None);
        assert_eq!(renewed.user_id().as_deref(), Some("u-1"));
    }

    #[test]
    fn a_forged_session_reads_as_empty() {
        let forged = cookies::seal(
            &BTreeMap::from([(USER_ID_KEY.to_string(), Value::from("admin"))]),
            60,
        )
        .unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            HeaderValue::from_str(&format!("s={forged}")).unwrap(),
        );
        assert!(session(&headers).user_id().is_none());
    }

    #[test]
    fn an_oversized_session_is_an_error() {
        let big = "x".repeat(5000);
        assert!(session(&HeaderMap::new()).insert("big", &big).is_err());
    }

    fn parts(accept: &str, uri: &str) -> Parts {
        Request::builder()
            .uri(uri)
            .header(header::ACCEPT, accept)
            .body(Body::empty())
            .unwrap()
            .into_parts()
            .0
    }

    #[tokio::test]
    async fn signed_out_browsers_are_sent_to_sign_in_with_return_to() {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.config.auth = Some(crate::config::Auth {
            session: Some(crate::config::SessionConfig {
                sign_in_path: Some("/login".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        });

        let mut p = parts("text/html,*/*", "/orgs/acme?tab=1");
        let rejection =
            <CurrentUser<String> as FromRequestParts<AppContext>>::from_request_parts(&mut p, &ctx)
                .await
                .unwrap_err();
        assert_eq!(rejection.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            rejection.headers()[header::LOCATION],
            "/login?return_to=/orgs/acme%3Ftab%3D1"
        );

        let mut p = parts("application/json", "/api/me");
        let rejection =
            <CurrentUser<String> as FromRequestParts<AppContext>>::from_request_parts(&mut p, &ctx)
                .await
                .unwrap_err();
        assert_eq!(rejection.status(), StatusCode::UNAUTHORIZED);

        let mut p = parts("text/html", "/");
        let MaybeCurrentUser(none) =
            <MaybeCurrentUser<String> as FromRequestParts<AppContext>>::from_request_parts(
                &mut p, &ctx,
            )
            .await
            .unwrap();
        assert!(none.is_none());
    }

    async fn ctx_with(session: crate::config::SessionConfig) -> AppContext {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.config.auth = Some(crate::config::Auth {
            session: Some(session),
            ..Default::default()
        });
        ctx
    }

    #[tokio::test]
    async fn navigational_formats_and_return_to_param_are_configurable() {
        let ctx = ctx_with(crate::config::SessionConfig {
            sign_in_path: Some("/users/sign_in?locale=en".to_string()),
            return_to_param: Some("next".to_string()),
            navigational_formats: Some(vec!["html".to_string(), "turbo_stream".to_string()]),
            ..Default::default()
        })
        .await;

        let res = signed_out(&parts("text/vnd.turbo-stream.html, text/html", "/a"), &ctx);
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            res.headers()[header::LOCATION],
            "/users/sign_in?locale=en&next=/a"
        );
        assert_eq!(
            signed_out(&parts("application/json", "/a"), &ctx).status(),
            StatusCode::UNAUTHORIZED
        );

        let ctx = ctx_with(crate::config::SessionConfig {
            sign_in_path: Some("/login".to_string()),
            navigational_formats: Some(vec!["*/*".to_string()]),
            ..Default::default()
        })
        .await;
        assert!(is_navigational(&parts("*/*", "/"), &ctx));
        assert!(!is_navigational(&parts("application/json", "/"), &ctx));

        let ctx = ctx_with(crate::config::SessionConfig {
            sign_in_path: Some("/login".to_string()),
            navigational_formats: Some(vec!["any".to_string()]),
            ..Default::default()
        })
        .await;
        assert_eq!(
            signed_out(&parts("application/json", "/api/me"), &ctx).status(),
            StatusCode::SEE_OTHER,
            "`any` redirects every request"
        );
        let (mut p, ()) = Request::builder()
            .uri("/api/me")
            .body(())
            .unwrap()
            .into_parts();
        p.headers.remove(header::ACCEPT);
        assert!(is_navigational(&p, &ctx), "even one with no Accept");

        let ctx = ctx_with(crate::config::SessionConfig {
            sign_in_path: Some("/login".to_string()),
            navigational_formats: Some(vec![]),
            ..Default::default()
        })
        .await;
        assert_eq!(
            signed_out(&parts("text/html", "/"), &ctx).status(),
            StatusCode::UNAUTHORIZED,
            "no navigational formats: everything gets 401"
        );
    }

    #[tokio::test]
    async fn return_to_is_the_full_path_under_a_nested_router() {
        use tower::ServiceExt as _;

        async fn settings(_user: CurrentUser<String>) -> &'static str {
            "secret"
        }

        let ctx = ctx_with(crate::config::SessionConfig {
            sign_in_path: Some("/login".to_string()),
            ..Default::default()
        })
        .await;
        let app = axum::Router::new()
            .nest(
                "/admin",
                axum::Router::new().route("/settings", axum::routing::get(settings)),
            )
            .with_state(ctx);

        let res = app
            .oneshot(
                Request::builder()
                    .uri("/admin/settings?tab=a%2Fb")
                    .header(header::ACCEPT, "text/html")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(
            res.headers()[header::LOCATION],
            "/login?return_to=/admin/settings%3Ftab%3Da%252Fb"
        );
    }

    #[test]
    fn return_to_keeps_slashes_and_encodes_the_rest() {
        assert_eq!(encode_return_to("/a/b"), "/a/b");
        assert_eq!(
            encode_return_to("/a b?x=1&y=%2F"),
            "/a+b%3Fx%3D1%26y%3D%252F"
        );
    }

    #[test]
    fn accepts_matches_whole_media_types() {
        assert!(accepts(Some("text/html;q=0.9"), "html"));
        assert!(accepts(Some("application/xhtml+xml"), "html"));
        assert!(!accepts(Some("text/htmlx"), "html"));
        assert!(accepts(Some("application/json"), "JSON"));
        assert!(accepts(
            Some("application/vnd.api+json"),
            "application/vnd.api+json"
        ));
        assert!(accepts(None, "*/*"));
        assert!(!accepts(None, "html"));
    }

    #[derive(Clone, Debug)]
    struct Admin;

    #[async_trait::async_trait]
    impl SessionUser for Admin {
        async fn find_by_session_id(_ctx: &AppContext, _id: &str) -> Result<Option<Self>> {
            Ok(None)
        }

        async fn on_signed_out(_ctx: &AppContext, parts: &Parts) -> Response {
            (
                StatusCode::FORBIDDEN,
                format!("no entry to {}", parts.uri.path()),
            )
                .into_response()
        }
    }

    #[tokio::test]
    async fn on_signed_out_can_be_overridden() {
        let ctx = ctx_with(crate::config::SessionConfig {
            sign_in_path: Some("/login".to_string()),
            ..Default::default()
        })
        .await;
        let mut p = parts("text/html", "/admin");
        let rejection =
            <CurrentUser<Admin> as FromRequestParts<AppContext>>::from_request_parts(&mut p, &ctx)
                .await
                .unwrap_err();
        assert_eq!(rejection.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn a_signed_in_request_yields_the_user() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let jar = SignedCookies::from_headers(
            &HeaderMap::new(),
            cookies::key(&ctx).unwrap(),
            CookieOptions::from_config(&ctx.config, &ctx.environment),
        );
        let res = respond(Session::from_jar(jar, Session::cookie_name(&ctx)).set_user_id("u-9"));

        let mut p = parts("text/html", "/");
        p.headers = echo_cookies(&res);
        let CurrentUser(id) =
            <CurrentUser<String> as FromRequestParts<AppContext>>::from_request_parts(&mut p, &ctx)
                .await
                .unwrap();
        assert_eq!(id, "u-9");
    }

    #[cfg(feature = "sqlite")]
    #[tokio::test]
    async fn a_second_reader_of_the_user_does_not_copy_the_session() {
        let mut ctx = ctx_with(crate::config::SessionConfig {
            store: crate::config::SessionStoreKind::Database,
            ..Default::default()
        })
        .await;
        ctx.db = loco_orm::Db::connect("sqlite::memory:").await.unwrap();
        let store = session_store::of(&ctx).await.unwrap();

        let mut copies = Vec::new();
        for items in [1, 200] {
            let id = format!("id-{items}");
            let record = store.record(BTreeMap::from([
                (USER_ID_KEY.to_string(), Value::from("u-9")),
                (
                    "cart".to_string(),
                    Value::from(vec!["an item".to_string(); items]),
                ),
            ]));
            let insert = Op::Insert {
                id: id.clone(),
                record,
            };
            store.apply(vec![insert]).await.unwrap();
            let jar = SignedCookies::from_headers(
                &HeaderMap::new(),
                cookies::key(&ctx).unwrap(),
                CookieOptions::from_config(&ctx.config, &ctx.environment),
            );
            let cookie = jar
                .options()
                .cookie(Session::cookie_name(&ctx), cookies::seal(&id, 60).unwrap());
            let mut p = parts("text/html", "/");
            p.headers = echo_cookies(&(jar.add(cookie), ()).into_response());
            p.extensions.insert(Arc::new(Runtime::default()));

            let SessionId(user) = SessionId::from_request_parts(&mut p, &ctx).await.unwrap();
            assert_eq!(user, "u-9");
            copies.push(allocation_counter::measure(|| {
                let mut read = std::pin::pin!(SessionId::from_request_parts(&mut p, &ctx));
                let waker = std::task::Waker::noop();
                let polled = read
                    .as_mut()
                    .poll(&mut std::task::Context::from_waker(waker));
                assert!(polled.is_ready());
            }));
        }
        assert_eq!(copies[0].count_total, copies[1].count_total);
    }

    fn flashed(res: &Response) -> Option<FlashData> {
        let jar = SignedCookies::from_headers(
            &echo_cookies(res),
            derive_key("session-test-secret"),
            opts(),
        );
        read_flash(&jar, &flash_cookie_name("s"))
    }

    #[test]
    fn the_response_builder_sends_the_session() {
        let signed_in = || session(&HeaderMap::new()).set_user_id("u-1");
        let flashed = || {
            let mut session = signed_in().flash("notice", "Saved").unwrap();
            session.flash.seeded = true;
            session
        };

        let res = crate::controller::format::render()
            .session(flashed())
            .unwrap()
            .redirect("/")
            .unwrap();

        assert_eq!(res.status(), StatusCode::SEE_OTHER);
        assert_eq!(res.headers()[header::LOCATION], "/");
        assert!(res.extensions().get::<FreshFlash>().is_some());
        let sent = |res: &Response| res.headers().get_all(header::SET_COOKIE).iter().count();
        assert_eq!(sent(&res), sent(&respond(flashed())));
        let back = session(&echo_cookies(&res));
        assert_eq!(back.user_id().as_deref(), Some("u-1"));
    }

    #[test]
    fn flash_sets_its_own_cookie_and_leaves_the_session_alone() {
        let res = respond(session(&HeaderMap::new()).flash("notice", "Saved").unwrap());
        let cookies: Vec<_> = res.headers().get_all(header::SET_COOKIE).iter().collect();
        assert_eq!(cookies.len(), 1, "only the flash cookie is written");
        assert!(cookies[0].to_str().unwrap().starts_with("s_flash="));
        let data = flashed(&res).unwrap();
        assert_eq!(data.m.get("notice").map(String::as_str), Some("Saved"));
        assert!(session(&echo_cookies(&res)).is_empty());
    }

    #[test]
    fn flash_input_drops_secret_fields() {
        let res = respond(
            session(&HeaderMap::new())
                .flash_input(&serde_json::json!({
                    "email": "a@example.com",
                    "password": "hunter2",
                    "password_confirmation": "hunter2",
                    "current_password": "hunter1",
                }))
                .unwrap(),
        );
        let data = flashed(&res).unwrap();
        assert_eq!(data.i.len(), 1);
        assert_eq!(data.i.get("email"), Some(&Value::from("a@example.com")));
    }

    #[test]
    fn flash_input_drops_secrets_by_name_part_at_any_depth() {
        let res = respond(
            session(&HeaderMap::new())
                .flash_input(&serde_json::json!({
                    "title": "Hi",
                    "Password": "x",
                    "user[password]": "x",
                    "api_key": "x",
                    "AuthToken": "x",
                    "otp_code": "x",
                    "card": { "number_last4": "4242", "CVC": "123", "cvv2": "123" },
                    "user": {
                        "name": "ann",
                        "client_secret": "x",
                        "keys": [{ "label": "laptop", "private_key": "x" }],
                    },
                    "tags": ["a", "b"],
                }))
                .unwrap(),
        );
        assert_eq!(
            serde_json::to_value(flashed(&res).unwrap().i).unwrap(),
            serde_json::json!({
                "title": "Hi",
                "card": { "number_last4": "4242" },
                "user": { "name": "ann", "keys": [{ "label": "laptop" }] },
                "tags": ["a", "b"],
            })
        );
    }

    #[test]
    fn the_flash_cookie_never_carries_filtered_input() {
        let res = respond(
            session(&HeaderMap::new())
                .flash_input(&serde_json::json!({ "nested": [{ "password": "hunter2" }] }))
                .unwrap(),
        );
        let data = serde_json::to_string(&flashed(&res).unwrap()).unwrap();
        assert!(!data.contains("hunter2"), "{data}");
        assert!(!data.contains("password"), "{data}");
    }

    #[test]
    fn the_flash_cookie_is_encrypted() {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};

        let res = respond(session(&HeaderMap::new()).flash("notice", "Saved").unwrap());
        let raw = res
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        // A signed-only cookie would carry base64url JSON with the message.
        let readable = raw
            .split(['=', ';', '.'])
            .filter_map(|part| URL_SAFE_NO_PAD.decode(part).ok())
            .any(|bytes| String::from_utf8_lossy(&bytes).contains("Saved"));
        assert!(!readable, "{raw}");
        assert_eq!(
            flashed(&res).unwrap().m.get("notice").map(String::as_str),
            Some("Saved")
        );
    }

    #[test]
    fn the_flash_cookie_is_measured_without_encrypting_it() {
        let key = derive_key("session-test-secret");
        for size in 0..8 {
            let mut flash = FlashData::default();
            flash.m.insert("notice".to_string(), "é".repeat(size));
            assert_eq!(
                flash_len(&flash).unwrap(),
                encode_flash(&flash, &key, "s_flash").unwrap().len()
            );
        }
    }

    #[test]
    fn flash_input_needs_an_object() {
        assert!(session(&HeaderMap::new()).flash_input(&vec![1, 2]).is_err());
    }

    #[test]
    fn oversize_flash_input_is_an_error_that_names_the_fix() {
        let err = session(&HeaderMap::new())
            .flash_input(&serde_json::json!({ "bio": "x".repeat(5000) }))
            .unwrap_err()
            .to_string();
        assert!(err.contains("flash_input"), "{err}");
        assert!(err.contains("fewer or shorter fields"), "{err}");
    }

    #[test]
    fn flash_errors_use_the_message_and_fall_back_to_the_code() {
        use std::collections::HashMap;

        use crate::validation::ValidationError;

        let error = |code: &str, message: Option<&str>| ValidationError {
            code: code.to_string(),
            message: message.map(str::to_string),
            params: HashMap::new(),
        };
        let errors = ModelValidationErrors {
            errors: BTreeMap::from([(
                "title".to_string(),
                vec![error("length", Some("too short")), error("taken", None)],
            )]),
        };
        let res = respond(session(&HeaderMap::new()).flash_errors(&errors).unwrap());
        let data = flashed(&res).unwrap();
        assert_eq!(
            data.e.get("title"),
            Some(&vec!["too short".to_string(), "taken".to_string()])
        );
    }

    #[test]
    fn a_flash_not_yet_shown_is_kept_when_another_is_added() {
        let first = respond(session(&HeaderMap::new()).flash("notice", "one").unwrap());
        let second = respond(
            session(&echo_cookies(&first))
                .flash("alert", "two")
                .unwrap(),
        );
        let data = flashed(&second).unwrap();
        assert_eq!(data.m.len(), 2);
    }

    #[test]
    fn a_merged_flash_tells_the_middleware_what_is_new() {
        let first = respond(session(&HeaderMap::new()).flash("notice", "one").unwrap());
        assert!(first.extensions().get::<FreshFlash>().is_none());
        let second = respond(
            session(&echo_cookies(&first))
                .flash("alert", "two")
                .unwrap(),
        );
        let fresh = &second.extensions().get::<FreshFlash>().unwrap().0;
        assert_eq!(fresh.m.len(), 1);
        assert_eq!(fresh.m.get("alert").map(String::as_str), Some("two"));
    }

    #[test]
    fn clear_and_renew_drop_a_flash_not_yet_shown() {
        let held = respond(
            session(&HeaderMap::new())
                .flash_input(&serde_json::json!({ "title": "old" }))
                .unwrap(),
        );
        for res in [
            respond(session(&echo_cookies(&held)).clear()),
            respond(session(&echo_cookies(&held)).renew().set_user_id("u-1")),
        ] {
            assert!(
                res.headers()
                    .get_all(header::SET_COOKIE)
                    .iter()
                    .any(|c| c.to_str().unwrap().starts_with("s_flash=;")),
                "the held flash is removed"
            );
            assert!(flashed(&res).is_none());
        }

        // A flash after clear() starts afresh.
        let res = respond(
            session(&echo_cookies(&held))
                .clear()
                .flash("notice", "Signed out")
                .unwrap(),
        );
        let data = flashed(&res).unwrap();
        assert!(data.i.is_empty(), "old input is gone");
        assert_eq!(data.m.get("notice").map(String::as_str), Some("Signed out"));
        assert!(res.extensions().get::<FreshFlash>().is_none());
    }

    #[test]
    fn a_session_that_flashes_nothing_sets_no_flash_cookie() {
        let res = respond(session(&HeaderMap::new()).set_user_id("u-1"));
        assert!(flashed(&res).is_none());
    }

    #[tokio::test]
    async fn the_flash_extractor_reads_what_the_middleware_stored() {
        let mut data = FlashData::default();
        data.m.insert("notice".to_string(), "Saved".to_string());
        data.e
            .insert("title".to_string(), vec!["blank".to_string()]);
        data.i.insert("title".to_string(), Value::from(""));
        let (mut p, ()) = Request::builder()
            .extension(Arc::new(data))
            .body(())
            .unwrap()
            .into_parts();
        let flash = <Flash as FromRequestParts<()>>::from_request_parts(&mut p, &())
            .await
            .unwrap();
        assert_eq!(flash.get("notice"), Some("Saved"));
        assert_eq!(flash.errors("title"), ["blank".to_string()]);
        assert_eq!(flash.errors("other"), [] as [String; 0]);
        assert_eq!(flash.old("title"), Some(&Value::from("")));
        assert_eq!(flash.iter().count(), 1);
        assert!(!flash.is_empty());

        let (mut bare, ()) = Request::builder().body(()).unwrap().into_parts();
        let none = <Flash as FromRequestParts<()>>::from_request_parts(&mut bare, &())
            .await
            .unwrap();
        assert!(none.is_empty());
    }
}
