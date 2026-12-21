//! The app's route table: which handler answers which path, and the URL
//! builders that read it.
//!
//! ```rust,ignore
//! // in a handler; `posts::show` is the handler fn itself, so renaming it
//! // breaks this line at compile time
//! let to = path(posts::show, post.id)?;                        // "/posts/42"
//! let to = path(tags::show, [("post_id", 1), ("tag", "rust")])?; // named
//! let abs = ctx.url_for(posts::show, post.id)?;                // with the host
//! ```
//!
//! A handler has an identity in the table when it was routed with a verb
//! method: `Routes::new().get("/{id}", show)`. A route added with
//! `.add("/{id}", get(show))` is in the table (and in the conflict report),
//! but the handler's type was erased before Loco saw it, so [`path`] cannot
//! find it.
//!
//! # How identity is carried (1.x)
//!
//! [`Routes`](super::Routes) and [`Handler`](super::routes::Handler) are
//! structs with all-public fields, so a new field for the handler's identity
//! would break every literal construction. Until 2.0 the identity travels in
//! a side [`journal`] instead: the verb methods note it, keyed by the route's
//! `uri` string, and [`AppRoutes::add_route`](super::AppRoutes::add_route)
//! claims it. A route whose note is not found gets no identity, never a
//! guessed one: its URL is missing, not wrong.

use std::{
    any::TypeId,
    collections::{BTreeMap, BTreeSet},
    fmt::{Display, Write as _},
    sync::{Arc, OnceLock},
};

use axum::http::Method;

use crate::{app::AppContext, controller::scope, Error, Result};

/// A handler's identity: its type, and the type's name for messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandlerId {
    type_id: TypeId,
    name: &'static str,
}

impl HandlerId {
    pub(crate) fn of<H: 'static>() -> Self {
        Self {
            type_id: TypeId::of::<H>(),
            name: std::any::type_name::<H>(),
        }
    }
}

/// One routed `(method, path)` pair.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RouteEntry {
    /// The HTTP method; `ANY` ([`RouteEntry::any_method`]) for a route that
    /// answers every method (`.add(uri, any(handler))`).
    pub method: Method,
    /// The full path pattern, prefixes applied: `/api/posts/{id}`.
    pub uri: String,
    /// The handler's type name (`my_app::controllers::posts::show`) when the
    /// route was added with a verb method (`.get(uri, handler)`); `None` for
    /// `.add(uri, get(handler))`, which erases the handler before Loco sees
    /// it.
    pub handler: Option<&'static str>,
    id: Option<TypeId>,
}

impl RouteEntry {
    pub(crate) fn new(method: Method, uri: String, handler: Option<HandlerId>) -> Self {
        Self {
            method,
            uri,
            handler: handler.map(|id| id.name),
            id: handler.map(|id| id.type_id),
        }
    }

    /// The method of an entry routed for every method: `ANY`, which is no
    /// real HTTP method.
    #[must_use]
    pub fn any_method() -> Method {
        Method::from_bytes(b"ANY").unwrap_or_default()
    }

    fn handler_label(&self) -> &'static str {
        self.handler.unwrap_or("no handler identity")
    }
}

/// The values that fill a route's `{params}`; build one with
/// [`PathArgs::positional`] or [`PathArgs::named`] when implementing
/// [`PathParams`] for your own type.
#[derive(Debug, Clone)]
pub struct PathArgs(Args);

#[derive(Debug, Clone)]
enum Args {
    None,
    Positional(String),
    Named(Vec<(String, String)>),
}

impl PathArgs {
    /// No values: for a route without `{params}`.
    #[must_use]
    pub const fn none() -> Self {
        Self(Args::None)
    }

    /// One value, for a route with exactly one `{param}`.
    pub fn positional(value: impl Display) -> Self {
        Self(Args::Positional(value.to_string()))
    }

    /// `(name, value)` pairs, one per `{param}`.
    pub fn named<K, V>(pairs: impl IntoIterator<Item = (K, V)>) -> Self
    where
        K: Into<String>,
        V: Display,
    {
        Self(Args::Named(
            pairs
                .into_iter()
                .map(|(name, value)| (name.into(), value.to_string()))
                .collect(),
        ))
    }
}

/// What [`path`] accepts as a route's parameters:
///
/// - `()` for a route without `{params}`;
/// - a single id (an integer, `&str`, `String`, `&String`, `Uuid`, `&Uuid`)
///   for a route with exactly one;
/// - `[("post_id", 1), ("comment_id", 9)]` (or a slice of such pairs, or a
///   `BTreeMap<String, String>`) by name.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot fill a route's path parameters",
    label = "pass `()`, one id, or `[(\"name\", value)]` pairs",
    note = "for your own id type, implement `PathParams` with `PathArgs::positional(self)`"
)]
pub trait PathParams {
    /// The values, positional or named.
    fn into_path_args(self) -> PathArgs;
}

impl PathParams for PathArgs {
    fn into_path_args(self) -> PathArgs {
        self
    }
}

impl PathParams for () {
    fn into_path_args(self) -> PathArgs {
        PathArgs::none()
    }
}

macro_rules! positional_path_params {
    ($($ty:ty),* $(,)?) => {
        $(
            impl PathParams for $ty {
                fn into_path_args(self) -> PathArgs {
                    PathArgs::positional(self)
                }
            }
        )*
    };
}

positional_path_params!(
    i16,
    i32,
    i64,
    isize,
    u16,
    u32,
    u64,
    usize,
    &str,
    String,
    uuid::Uuid,
);

/// A record fills its route's single `{param}` with its `to_param` (the key
/// unless the model says otherwise): `path(posts::show, &post)`.
#[cfg(loco_db)]
impl<T: crate::orm::ToParam> PathParams for &T {
    fn into_path_args(self) -> PathArgs {
        PathArgs::positional(self.to_param())
    }
}

impl<V: Display, const N: usize> PathParams for [(&str, V); N] {
    fn into_path_args(self) -> PathArgs {
        PathArgs::named(self)
    }
}

impl<V: Display> PathParams for &[(&str, V)] {
    fn into_path_args(self) -> PathArgs {
        PathArgs::named(self.iter().map(|(name, value)| (*name, value)))
    }
}

impl PathParams for BTreeMap<String, String> {
    fn into_path_args(self) -> PathArgs {
        PathArgs::named(self)
    }
}

/// A piece of a route pattern.
enum Piece<'a> {
    Literal(String),
    Param { name: &'a str, wildcard: bool },
}

/// Splits `/posts/{id}/files/{*rest}` into literals and params. `{{` and `}}`
/// are the router's escapes for literal braces.
fn parse(uri: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut literal = String::new();
    let mut rest = uri;
    while let Some(pos) = rest.find(['{', '}']) {
        literal.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(after) = tail.strip_prefix("{{") {
            literal.push('{');
            rest = after;
        } else if let Some(after) = tail.strip_prefix("}}") {
            literal.push('}');
            rest = after;
        } else if let Some(end) = tail.find('}').filter(|_| tail.starts_with('{')) {
            if !literal.is_empty() {
                pieces.push(Piece::Literal(std::mem::take(&mut literal)));
            }
            let name = &tail[1..end];
            let (name, wildcard) = name
                .strip_prefix('*')
                .map_or((name, false), |name| (name, true));
            pieces.push(Piece::Param { name, wildcard });
            rest = &tail[end + 1..];
        } else {
            // A stray brace the router would have rejected; keep it as it is.
            literal.push_str(&tail[..1]);
            rest = &tail[1..];
        }
    }
    literal.push_str(rest);
    if !literal.is_empty() {
        pieces.push(Piece::Literal(literal));
    }
    pieces
}

/// Percent-encodes one parameter value. A `{*wildcard}` spans segments, so
/// its `/` stays.
fn encode(value: &str, keep_slash: bool, out: &mut String) {
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~')
            || (keep_slash && byte == b'/')
        {
            out.push(char::from(byte));
        } else {
            // Writing to a `String` cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
}

/// Refuses a value a browser would not keep as it is: `.` and `..` (which
/// stay unencoded, and `%2E` is decoded back) are resolved away, so the link
/// would point at another route. A wildcard value spans segments, so each of
/// its segments is checked, and an empty one (`a//b`, or a leading `/`) is
/// refused too; a trailing `/` is kept.
fn check_segments(uri: &str, name: &str, value: &str, wildcard: bool) -> Result<()> {
    let bad = |segment: &str| matches!(segment, "." | "..");
    let refused = if wildcard {
        let inner = value.strip_suffix('/').unwrap_or(value);
        inner
            .split('/')
            .any(|segment| segment.is_empty() || bad(segment))
    } else {
        bad(value)
    };
    if refused {
        return Err(Error::Message(format!(
            "route `{uri}`: the value for `{name}` (`{value}`) has an empty, `.` or `..` path \
             segment, which a browser resolves away"
        )));
    }
    Ok(())
}

/// Fills the `{params}` of `uri` with `args`.
pub(crate) fn fill(uri: &str, args: PathArgs) -> Result<String> {
    let pieces = parse(uri);
    let names: Vec<&str> = pieces
        .iter()
        .filter_map(|piece| match piece {
            Piece::Param { name, .. } => Some(*name),
            Piece::Literal(_) => None,
        })
        .collect();

    let values: Vec<(String, String)> = match args.0 {
        Args::None => Vec::new(),
        Args::Named(pairs) => pairs,
        Args::Positional(value) => {
            if names.len() != 1 {
                return Err(Error::Message(format!(
                    "route `{uri}` has {} parameters; a single value fills a route with exactly \
                     one. Pass them by name: `[(\"name\", value), ..]`",
                    names.len()
                )));
            }
            vec![(names[0].to_string(), value)]
        }
    };

    if let Some((extra, _)) = values
        .iter()
        .find(|(name, _)| !names.contains(&name.as_str()))
    {
        return Err(Error::Message(format!(
            "route `{uri}` has no `{extra}` parameter"
        )));
    }

    let mut out = String::with_capacity(uri.len());
    for piece in &pieces {
        match piece {
            Piece::Literal(literal) => out.push_str(literal),
            Piece::Param { name, wildcard } => {
                let value = values
                    .iter()
                    .rev()
                    .find(|(given, _)| given == name)
                    .map(|(_, value)| value.as_str())
                    .ok_or_else(|| {
                        Error::Message(format!("route `{uri}` needs a value for `{name}`"))
                    })?;
                if value.is_empty() {
                    return Err(Error::Message(format!(
                        "route `{uri}`: the value for `{name}` is empty"
                    )));
                }
                check_segments(uri, name, value, *wildcard)?;
                encode(value, *wildcard, &mut out);
            }
        }
    }
    Ok(out)
}

/// `my_app::controllers::posts::show` is named by `posts::show`, by `show`,
/// and by its full name.
fn name_matches(full: &str, name: &str) -> bool {
    full == name
        || full
            .strip_suffix(name)
            .is_some_and(|head| head.ends_with("::"))
}

#[derive(Debug)]
struct Inner {
    entries: Vec<RouteEntry>,
}

/// Every route of the running app, and the URL builders over it.
///
/// It lives on [`AppContext::routes`] and is filled once, at boot, from
/// `Hooks::routes`, in every process (server, worker, task, seed, scheduler);
/// before that, or in a context made with [`AppContext::builder`] without
/// one, every lookup is an error. In a handler the free
/// function [`path`] reads the same table without a `ctx`.
#[derive(Clone, Default, Debug)]
pub struct RouteTable(Arc<OnceLock<Inner>>);

impl RouteTable {
    /// A table that already holds `entries`.
    pub(crate) fn filled(entries: Vec<RouteEntry>) -> Self {
        let table = Self::default();
        let _ = table.fill(entries);
        table
    }

    /// Fills the table. A table is filled once; when it already is, the
    /// entries come back.
    pub(crate) fn fill(&self, entries: Vec<RouteEntry>) -> Option<Vec<RouteEntry>> {
        self.0
            .set(Inner { entries })
            .err()
            .map(|inner| inner.entries)
    }

    /// Whether the router was built, so the table has its routes.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.0.get().is_some()
    }

    /// Every routed `(method, path)`, in registration order.
    #[must_use]
    pub fn entries(&self) -> &[RouteEntry] {
        self.0
            .get()
            .map(|inner| inner.entries.as_slice())
            .unwrap_or_default()
    }

    /// The path of the route `handler` answers, its `{params}` filled:
    /// `routes.path(posts::show, 42)` is `/posts/42`.
    ///
    /// # Errors
    ///
    /// When `handler` is not in the table (it was routed with `.add(..)`, or
    /// not at all), when it is routed at more than one path (use
    /// [`RouteTable::path_at`]), and when `params` does not match the route's
    /// `{params}`.
    // The handler is taken by value only to name its type; fn items are
    // zero-sized.
    #[allow(clippy::needless_pass_by_value)]
    pub fn path<H, T>(&self, handler: H, params: impl PathParams) -> Result<String>
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        let _ = handler;
        let id = HandlerId::of::<H>();
        let uri = self.only_uri(id.name, &self.uris_of(id.type_id))?;
        fill(uri, params.into_path_args())
    }

    /// The route pattern `uri` (as [`RouteEntry::uri`] spells it) with its
    /// `{params}` filled. This is the way out when one handler is routed at
    /// several paths.
    ///
    /// # Errors
    ///
    /// When no route has that pattern, or `params` does not match it.
    pub fn path_at(&self, uri: &str, params: impl PathParams) -> Result<String> {
        if !self.entries().iter().any(|entry| entry.uri == uri) {
            return Err(Error::Message(format!(
                "no route `{uri}` in the route table{}",
                self.not_ready_hint()
            )));
        }
        fill(uri, params.into_path_args())
    }

    /// Like [`RouteTable::path`], with the handler given by name: the full
    /// type name or any `::` suffix of it (`posts::show`, `show`). This is
    /// what the Tera function `path(to="posts::show", id=1)` calls; in Rust
    /// prefer [`RouteTable::path`], which the compiler checks.
    ///
    /// # Errors
    ///
    /// When no handler or more than one handler has that name, plus the
    /// errors of [`RouteTable::path`].
    pub fn path_by_name(&self, name: &str, params: &BTreeMap<String, String>) -> Result<String> {
        let mut candidates: Vec<(TypeId, &'static str)> = Vec::new();
        for entry in self.entries() {
            if let (Some(id), Some(full)) = (entry.id, entry.handler)
                && name_matches(full, name)
                && !candidates.iter().any(|(seen, _)| *seen == id)
            {
                candidates.push((id, full));
            }
        }
        match candidates.as_slice() {
            [] => Err(Error::Message(format!(
                "no route handler named `{name}`{}. Only routes added with a verb method \
                 (`.get(uri, handler)`) are known by handler",
                self.not_ready_hint()
            ))),
            [(id, full)] => {
                let uri = self.only_uri(full, &self.uris_of(*id))?;
                fill(
                    uri,
                    PathArgs::named(params.iter().map(|(k, v)| (k.as_str(), v))),
                )
            }
            several => Err(Error::Message(format!(
                "`{name}` names {} handlers ({}); write more of the path",
                several.len(),
                several
                    .iter()
                    .map(|(_, full)| *full)
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// The distinct paths `id` is routed at.
    fn uris_of(&self, id: TypeId) -> Vec<&str> {
        let mut uris: Vec<&str> = Vec::new();
        for entry in self.entries() {
            if entry.id == Some(id) && !uris.contains(&entry.uri.as_str()) {
                uris.push(entry.uri.as_str());
            }
        }
        uris
    }

    fn only_uri<'a>(&self, handler: &str, uris: &[&'a str]) -> Result<&'a str> {
        match uris {
            [uri] => Ok(*uri),
            [] => Err(Error::Message(format!(
                "no route for handler `{handler}`{}. `path()` knows the routes added with a verb \
                 method: `.get(uri, handler)`, not `.add(uri, get(handler))`",
                self.not_ready_hint()
            ))),
            several => Err(Error::Message(format!(
                "handler `{handler}` is routed at {} paths ({}), so its path is ambiguous; use \
                 RouteTable::path_at",
                several.len(),
                several.join(", ")
            ))),
        }
    }

    fn not_ready_hint(&self) -> &'static str {
        if self.is_ready() {
            ""
        } else {
            " (the route table is empty: it is filled at boot, and this context was not booted)"
        }
    }
}

/// The path of the route `handler` answers, with its `{params}` filled.
///
/// ```rust,ignore
/// let to = path(posts::show, post.id)?;                        // "/posts/42"
/// let to = path(tags::show, [("post_id", 1), ("tag", "rust")])?; // by name
/// let to = path(posts::index, ())?;                            // no params
/// format::redirect(&path(posts::show, post.id)?)
/// ```
///
/// `handler` is the handler fn itself, so a renamed or removed handler is a
/// compile error here rather than a dead link.
///
/// This reads the table of the request being served. Outside a request (a
/// worker, a task, a mailer) use [`AppContext::path`] or
/// [`AppContext::url_for`].
///
/// # Errors
///
/// Outside a request, and the errors of [`RouteTable::path`].
pub fn path<H, T>(handler: H, params: impl PathParams) -> Result<String>
where
    H: axum::handler::Handler<T, AppContext>,
    T: 'static,
{
    scope::routes()
        .ok_or_else(|| {
            Error::Message(
                "path() reads the route table of the request being served, and there is none \
                 here; use ctx.path(..) or ctx.url_for(..)"
                    .to_string(),
            )
        })?
        .path(handler, params)
}

/// What [`check`] found: `errors` stop the boot, `warnings` are logged once,
/// `notes` are for `cargo loco routes` and debug logs.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RouteReport {
    pub(crate) errors: Vec<String>,
    pub(crate) warnings: Vec<String>,
    pub(crate) notes: Vec<String>,
}

fn block(title: &str, lines: &[String]) -> String {
    let mut out = format!("{title} ({}):", lines.len());
    for line in lines {
        out.push_str("\n  - ");
        out.push_str(line);
    }
    out
}

impl RouteReport {
    /// Every conflict, as the one message the boot error carries.
    pub(crate) fn error_message(&self) -> String {
        block("route conflicts", &self.errors)
    }

    /// Every warning, as one log record.
    pub(crate) fn warning_message(&self) -> String {
        block("suspicious routes", &self.warnings)
    }
}

/// One warning per handler routed at more than one path, where `path()` by
/// handler name cannot tell which URL is meant.
fn ambiguous_handler_warnings(entries: &[RouteEntry]) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut by_handler: Vec<(TypeId, &'static str, Vec<&str>)> = Vec::new();
    for entry in entries {
        let (Some(id), Some(name)) = (entry.id, entry.handler) else {
            continue;
        };
        let uri = entry.uri.as_str();
        match by_handler.iter_mut().find(|(seen, ..)| *seen == id) {
            Some((_, _, uris)) => {
                if !uris.contains(&uri) {
                    uris.push(uri);
                }
            }
            None => by_handler.push((id, name, vec![uri])),
        }
    }
    for (_, name, uris) in &by_handler {
        if uris.len() > 1 {
            warnings.push(format!(
                "{name} is routed at {} paths ({}): path({name}, ..) is ambiguous; use \
                 RouteTable::path_at",
                uris.len(),
                uris.join(", ")
            ));
        }
    }
    warnings
}

/// How many routes the wildcard warning names before it only counts them.
const WILDCARD_SHADOW_LISTED: usize = 5;

/// Finds every route conflict in one pass, where the router itself stops at
/// the first one and names no controller.
///
/// Errors are what the router refuses: one `(method, path)` routed twice, and
/// two path patterns the same request matches (`/posts/{id}` and
/// `/posts/{slug}`), whatever their methods, because the router keeps one
/// tree for all methods.
#[allow(clippy::too_many_lines)]
pub fn check(entries: &[RouteEntry]) -> RouteReport {
    let mut report = RouteReport::default();

    let mut by_route: BTreeMap<(&str, &str), Vec<&RouteEntry>> = BTreeMap::new();
    let mut by_uri: BTreeMap<&str, Vec<&RouteEntry>> = BTreeMap::new();
    for entry in entries {
        by_route
            .entry((entry.uri.as_str(), entry.method.as_str()))
            .or_default()
            .push(entry);
        by_uri.entry(entry.uri.as_str()).or_default().push(entry);
    }
    let at = |uri: &str| {
        by_uri.get(uri).map_or_else(
            || uri.to_string(),
            |routed| {
                let handlers = routed
                    .iter()
                    .map(|entry| format!("{} {}", entry.method, entry.handler_label()))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{uri} ({handlers})")
            },
        )
    };

    for ((uri, method), routed) in &by_route {
        if routed.len() > 1 {
            report.errors.push(format!(
                "{method} {uri} is routed {} times: {}",
                routed.len(),
                routed
                    .iter()
                    .map(|entry| entry.handler_label())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }

    // The router axum builds on; inserting every path into a scratch one
    // collects all the structural conflicts instead of the first.
    let mut router = matchit::Router::<()>::new();
    let mut inserted = BTreeSet::new();
    for entry in entries {
        let uri = entry.uri.as_str();
        if !inserted.insert(uri) {
            continue;
        }
        // axum refuses (panics on) the 0.7 capture syntax before matchit
        // sees the path.
        if let Some(segment) = uri
            .split('/')
            .find(|segment| segment.starts_with(':') || segment.starts_with('*'))
        {
            report.errors.push(format!(
                "{}: the segment `{segment}` starts with `{}`, which axum 0.8 refuses; write a \
                 capture as `{{name}}` and a wildcard as `{{*name}}`",
                at(uri),
                &segment[..1]
            ));
            continue;
        }
        match router.insert(uri, ()) {
            Ok(()) => {}
            Err(matchit::InsertError::Conflict { with }) => report.errors.push(format!(
                "{} conflicts with {}: one request matches both",
                at(uri),
                at(&with)
            )),
            Err(err) => report.errors.push(format!("{}: {err}", at(uri))),
        }
    }

    report.warnings.extend(ambiguous_handler_warnings(entries));

    // (No trailing-slash check: every uri is normalized without its trailing
    // `/` before it gets here, so `/posts` and `/posts/` are one route.)
    for uri in by_uri.keys() {
        if let Some(wildcard_at) = uri.find("{*") {
            let prefix = &uri[..wildcard_at];
            // A root catch-all (`/{*path}`: an SPA, static files) is under
            // every route by design; listing them all says nothing.
            if prefix == "/" {
                continue;
            }
            let narrower: Vec<&str> = by_uri
                .keys()
                .filter(|other| *other != uri && other.starts_with(prefix))
                .copied()
                .collect();
            if !narrower.is_empty() {
                let shown = narrower
                    .iter()
                    .take(WILDCARD_SHADOW_LISTED)
                    .copied()
                    .collect::<Vec<_>>()
                    .join(", ");
                let more = narrower.len().saturating_sub(WILDCARD_SHADOW_LISTED);
                let more = if more == 0 {
                    String::new()
                } else {
                    format!(" and {more} more")
                };
                report.warnings.push(format!(
                    "{} also matches the paths of {shown}{more}; the narrower route wins",
                    at(uri),
                ));
            }
        }
    }

    let anonymous: Vec<String> = entries
        .iter()
        .filter(|entry| entry.id.is_none())
        .map(|entry| format!("{} {}", entry.method, entry.uri))
        .collect();
    if !anonymous.is_empty() {
        report.notes.push(format!(
            "{} routes have no handler identity, so path() cannot build their URLs (route them \
             with a verb method: `.get(uri, handler)` instead of `.add(uri, get(handler))`): {}",
            anonymous.len(),
            anonymous.join(", ")
        ));
    }

    report
}

/// Logs what [`check`] found that does not stop the boot.
pub fn log_report(report: &RouteReport) {
    if !report.warnings.is_empty() {
        tracing::warn!("{}", report.warning_message());
    }
    for note in &report.notes {
        tracing::debug!("{note}");
    }
}

/// The side channel that carries a handler's identity from the verb method
/// that saw its type to the [`AppRoutes`](super::AppRoutes) that mounts it.
///
/// A note is keyed by the address of the route's `uri` buffer, which stays
/// put while the [`Handler`](super::routes::Handler) moves between `Vec`s,
/// and is checked against the uri text and the method before it is believed.
/// Every `Routes` method that makes a `uri` string tells the journal, so a
/// freed address that is reused cannot be read as the old route. What is left
/// is a `Handler` whose public fields were edited by hand after a verb method
/// built it; 2.0 replaces all of this with a private field.
///
/// The journal is a thread-local: `Hooks::routes` is a sync fn, so the routes
/// are built and mounted on one thread. Routes built on another thread get no
/// identity.
///
/// Its limits, all of which leave a route without identity (served, but
/// unknown to `path()`), never with a guessed one, except the first:
///
/// - a `Handler` built as a literal, or edited after a verb method built it,
///   at a reused address with the same uri text and method, takes the old
///   route's identity;
/// - routes built on another thread have none;
/// - at most `CAPACITY` (4096) unclaimed notes are kept (routes built but not yet
///   added to an `AppRoutes`); past that the oldest half are dropped, and a
///   debug build warns.
pub mod journal {
    use std::cell::RefCell;

    use axum::http::Method;

    use super::HandlerId;

    struct Note {
        key: usize,
        uri: String,
        method: Method,
        id: HandlerId,
    }

    /// Notes nobody claimed (a `Routes` that was built and dropped) go when
    /// their address is reused, when the framework starts a fresh journal
    /// for `Hooks::routes`, or here.
    pub const CAPACITY: usize = 4096;

    thread_local! {
        static NOTES: RefCell<Vec<Note>> = const { RefCell::new(Vec::new()) };
    }

    /// Runs `f` on the notes. `None` only while the thread is being torn
    /// down, when there is nothing left to route.
    fn with_notes<R>(f: impl FnOnce(&mut Vec<Note>) -> R) -> Option<R> {
        NOTES.try_with(|notes| f(&mut notes.borrow_mut())).ok()
    }

    /// A string without a buffer has no address of its own.
    #[allow(clippy::ptr_arg)]
    fn key(uri: &String) -> Option<usize> {
        (uri.capacity() > 0).then(|| uri.as_ptr() as usize)
    }

    /// An owned copy of `uri` that always has a buffer, so that it has an
    /// address the journal can key on (an empty `String` has none).
    pub fn owned_uri(uri: &str) -> String {
        let mut owned = String::with_capacity(uri.len().max(1));
        owned.push_str(uri);
        owned
    }

    /// Notes that the route at `uri` runs the handler `id`.
    #[allow(clippy::ptr_arg)]
    pub fn record(uri: &String, method: &Method, id: HandlerId) {
        let Some(key) = key(uri) else { return };
        with_notes(|notes| {
            notes.retain(|note| note.key != key);
            if notes.len() >= CAPACITY {
                #[cfg(debug_assertions)]
                tracing::warn!(
                    capacity = CAPACITY,
                    "the route journal is full: {} routes were built but not added to an \
                     AppRoutes; the oldest {} lose their handler identity, so path() cannot \
                     build their URLs",
                    notes.len(),
                    CAPACITY / 2
                );
                drop(notes.drain(..CAPACITY / 2));
            }
            notes.push(Note {
                key,
                uri: uri.clone(),
                method: method.clone(),
                id,
            });
        });
    }

    /// A new `uri` string with no identity: whatever was noted at its
    /// address is stale.
    #[allow(clippy::ptr_arg)]
    pub fn forget(uri: &String) {
        let Some(key) = key(uri) else { return };
        with_notes(|notes| notes.retain(|note| note.key != key));
    }

    /// The route at `from` now lives at `to`: `nest` rewrote its uri
    /// (`moved`), or the handler was cloned (`!moved`, both are routes).
    #[allow(clippy::ptr_arg)]
    pub fn follow(from: &String, to: &String, moved: bool) {
        let Some(to_key) = key(to) else { return };
        with_notes(|notes| {
            notes.retain(|note| note.key != to_key);
            let Some(from_key) = key(from) else { return };
            let Some(index) = notes
                .iter()
                .position(|note| note.key == from_key && note.uri == *from)
            else {
                return;
            };
            if moved {
                notes[index].key = to_key;
                notes[index].uri.clone_from(to);
            } else {
                let copy = Note {
                    key: to_key,
                    uri: to.clone(),
                    method: notes[index].method.clone(),
                    id: notes[index].id,
                };
                notes.push(copy);
            }
        });
    }

    /// Takes the identity noted for the route at `uri`, if the note still
    /// describes it: same buffer, same text, same single method.
    #[allow(clippy::ptr_arg)]
    pub fn claim(uri: &String, actions: &[Method]) -> Option<HandlerId> {
        let key = key(uri)?;
        with_notes(|notes| {
            let index = notes.iter().position(|note| note.key == key)?;
            let note = notes.swap_remove(index);
            (note.uri == *uri && actions == [note.method]).then_some(note.id)
        })
        .flatten()
    }

    /// Runs `build` (the app's `Hooks::routes`) on a fresh journal, so the
    /// table holds only what that call built and mounted.
    pub fn fresh<R>(build: impl FnOnce() -> R) -> R {
        with_notes(Vec::clear);
        let result = build();
        with_notes(Vec::clear);
        result
    }
}

/// The Tera side of [`path`].
pub mod tera_functions {
    use std::collections::BTreeMap;

    use tera::{Kwargs, State, TeraResult, Value};

    use crate::controller::scope;

    /// `path(to="posts::show", id=post.id)`: the path of the route the
    /// handler `posts::show` answers. Every argument but `to` fills the
    /// `{param}` of that name.
    #[allow(clippy::needless_pass_by_value)]
    fn path(kwargs: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let to: String = kwargs.must_get("to")?;
        let mut params = BTreeMap::new();
        for (name, value) in kwargs.iter() {
            let name = name.to_string();
            if name == "to" {
                continue;
            }
            // Only scalars that print as one path segment: a float, a null,
            // a list or a map would print as something no route expects.
            let value = if let Some(text) = value.as_str() {
                text.to_string()
            } else if let Some(int) = value.as_i128() {
                int.to_string()
            } else if let Some(int) = value.as_u128() {
                int.to_string()
            } else if let Some(flag) = value.as_bool() {
                flag.to_string()
            } else {
                return Err(tera::Error::message(format!(
                    "path(to=\"{to}\"): `{name}` is a {}; pass a string, an integer or a bool",
                    value.name()
                )));
            };
            params.insert(name, value);
        }
        let routes = scope::routes().ok_or_else(|| {
            tera::Error::message(
                "path() needs the request being served; when rendering elsewhere (a mailer), \
                 build the URL in Rust with ctx.url_for(..) and pass it in",
            )
        })?;
        routes
            .path_by_name(&to, &params)
            // Percent-encoded, so there is nothing left to escape.
            .map(|path| Value::safe_string(&path))
            .map_err(tera::Error::message)
    }

    pub fn register(tera: &mut tera::Tera) {
        tera.register_function("path", path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        controller::{AppRoutes, Routes},
        prelude::*,
    };

    async fn index() -> Result<Response> {
        format::empty()
    }

    async fn show() -> Result<Response> {
        format::empty()
    }

    async fn comment() -> Result<Response> {
        format::empty()
    }

    async fn files() -> Result<Response> {
        format::empty()
    }

    async fn other() -> Result<Response> {
        format::empty()
    }

    fn table(routes: &AppRoutes) -> RouteTable {
        RouteTable::filled(routes.route_entries())
    }

    fn posts() -> AppRoutes {
        AppRoutes::empty().prefix("api").add_route(
            Routes::new()
                .prefix("posts")
                .get("/", index)
                .get("/{id}", show)
                .get("/{id}/comments/{comment_id}", comment)
                .get("/{id}/files/{*rest}", files)
                .add("/legacy", get(other)),
        )
    }

    fn message<T: std::fmt::Debug>(result: Result<T>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn positional_and_named_params() {
        let table = table(&posts());
        assert_eq!(table.path(index, ()).unwrap(), "/api/posts");
        assert_eq!(table.path(show, 42).unwrap(), "/api/posts/42");
        assert_eq!(table.path(show, "a-slug").unwrap(), "/api/posts/a-slug");
        assert_eq!(table.path(show, [("id", 42)]).unwrap(), "/api/posts/42");
        assert_eq!(
            table.path(comment, [("id", 1), ("comment_id", 9)]).unwrap(),
            "/api/posts/1/comments/9"
        );
        let pairs = [("comment_id", "9"), ("id", "1")];
        assert_eq!(
            table.path(comment, &pairs[..]).unwrap(),
            "/api/posts/1/comments/9"
        );
    }

    #[test]
    fn missing_or_extra_param_errors() {
        let table = table(&posts());
        assert!(message(table.path(show, ())).contains("needs a value for `id`"));
        assert!(
            message(table.path(comment, [("id", 9)])).contains("needs a value for `comment_id`")
        );
        assert!(
            message(table.path(show, [("id", 1), ("page", 2)])).contains("has no `page` parameter")
        );
        assert!(message(table.path(index, 1)).contains("has 0 parameters"));
        assert!(message(table.path(comment, 1)).contains("has 2 parameters"));
        assert!(message(table.path(show, "")).contains("is empty"));
    }

    #[test]
    fn values_are_percent_encoded() {
        let table = table(&posts());
        assert_eq!(
            table.path(show, "a b/c?d").unwrap(),
            "/api/posts/a%20b%2Fc%3Fd"
        );
        assert_eq!(table.path(show, "é").unwrap(), "/api/posts/%C3%A9");
        // A wildcard spans segments: its slashes stay.
        assert_eq!(
            table
                .path(files, [("id", "1"), ("rest", "a b/c.txt")])
                .unwrap(),
            "/api/posts/1/files/a%20b/c.txt"
        );
    }

    #[test]
    fn prefix_and_nest_are_applied() {
        let nested = Routes::new().get("/", index).get("/{id}", show);
        let routes = AppRoutes::empty()
            .prefix("v1")
            .add_route(Routes::new().prefix("admin").nest("/posts", nested));
        let table = table(&routes);
        assert_eq!(table.path(index, ()).unwrap(), "/v1/admin/posts");
        assert_eq!(table.path(show, 3).unwrap(), "/v1/admin/posts/3");
    }

    #[test]
    fn merge_layer_and_clone_keep_identity() {
        let merged = Routes::new()
            .merge(Routes::new().get("/a/{id}", show))
            .layer(tower::layer::util::Identity::new());
        let copy = merged.clone();
        let table = table(&AppRoutes::empty().add_route(copy));
        assert_eq!(table.path(show, 1).unwrap(), "/a/1");
        drop(merged);
    }

    #[test]
    fn same_handler_at_two_paths_is_ambiguous() {
        let routes = AppRoutes::empty().add_route(Routes::new().get("/a", index).get("/b", index));
        let table = table(&routes);
        let err = message(table.path(index, ()));
        assert!(err.contains("is routed at 2 paths (/a, /b)"), "{err}");
        assert!(err.contains("RouteTable::path_at"), "{err}");
        assert_eq!(table.path_at("/b", ()).unwrap(), "/b");
        assert!(message(table.path_at("/c", ())).contains("no route `/c`"));
    }

    #[test]
    fn add_route_has_no_handler() {
        let table = table(&posts());
        let legacy = table
            .entries()
            .iter()
            .find(|entry| entry.uri == "/api/posts/legacy")
            .unwrap();
        assert_eq!(legacy.method, Method::GET);
        assert!(legacy.handler.is_none());
        let err = message(table.path(other, ()));
        assert!(err.contains("no route for handler"), "{err}");
        assert!(err.contains(".get(uri, handler)"), "{err}");

        let shown = table
            .entries()
            .iter()
            .find(|entry| entry.uri == "/api/posts/{id}")
            .unwrap();
        assert!(shown.handler.unwrap().ends_with("::show"));
    }

    #[test]
    fn an_empty_table_says_why() {
        let table = RouteTable::default();
        assert!(!table.is_ready());
        assert!(table.entries().is_empty());
        assert!(message(table.path(show, 1)).contains("the route table is empty"));
    }

    #[test]
    fn path_outside_a_request_points_at_ctx() {
        assert!(message(path(show, 1)).contains("ctx.url_for"));
    }

    #[test]
    fn handlers_are_found_by_name_suffix() {
        let table = table(&posts());
        let id = BTreeMap::from([("id".to_string(), "7".to_string())]);
        assert_eq!(table.path_by_name("show", &id).unwrap(), "/api/posts/7");
        assert_eq!(
            table.path_by_name("tests::show", &id).unwrap(),
            "/api/posts/7"
        );
        assert_eq!(
            table
                .path_by_name(std::any::type_name_of_val(&show), &id)
                .unwrap(),
            "/api/posts/7"
        );
        // A suffix ends at a `::`: `how` is not `show`.
        assert!(message(table.path_by_name("how", &id)).contains("no route handler named `how`"));
    }

    #[test]
    fn an_ambiguous_name_lists_the_candidates() {
        mod admin {
            use crate::prelude::*;

            pub async fn show() -> Result<Response> {
                format::empty()
            }
        }
        let routes = AppRoutes::empty()
            .add_route(Routes::new().get("/posts/{id}", show))
            .add_route(Routes::new().get("/admin/{id}", admin::show));
        let table = table(&routes);
        let id = BTreeMap::from([("id".to_string(), "7".to_string())]);
        let err = message(table.path_by_name("show", &id));
        assert!(err.contains("names 2 handlers"), "{err}");
        assert!(err.contains("admin::show"), "{err}");
        assert_eq!(table.path_by_name("admin::show", &id).unwrap(), "/admin/7");
    }

    #[test]
    fn identical_route_sets_each_keep_their_own_identity() {
        // Two controllers with the same verb + uri sequence, built before
        // either is mounted: content alone cannot tell them apart. Neither
        // may get the other's handler.
        let first = Routes::new().get("/", index).get("/{id}", show);
        let second = Routes::new().get("/", other).get("/{id}", comment);
        let routes = AppRoutes::empty()
            .nest_route("second", second)
            .nest_route("first", first);
        let table = table(&routes);
        assert_eq!(table.path(index, ()).unwrap(), "/first");
        assert_eq!(table.path(show, 1).unwrap(), "/first/1");
        assert_eq!(table.path(other, ()).unwrap(), "/second");
        assert_eq!(table.path(comment, 1).unwrap(), "/second/1");
    }

    #[test]
    fn a_reused_uri_does_not_inherit_a_dropped_routes_identity() {
        // Whatever address the dropped route's uri had, an `.add` route that
        // comes after it has no identity, never the dropped one's.
        for _ in 0..64 {
            drop(Routes::new().get("/same", show));
            let routes = AppRoutes::empty().add_route(Routes::new().add("/same", get(other)));
            assert!(routes.route_entries()[0].handler.is_none());
        }
    }

    #[test]
    fn routes_built_outside_hooks_have_no_identity() {
        // The framework calls `Hooks::routes` on a fresh journal; a `Routes`
        // built before that (a `static`, say) is routed, but not by handler.
        let early = Routes::new().get("/early", index);
        let routes = journal::fresh(|| {
            AppRoutes::empty()
                .add_route(early)
                .add_route(Routes::new().get("/late", show))
        });
        let table = table(&routes);
        assert_eq!(table.entries().len(), 2);
        assert!(table.entries()[0].handler.is_none());
        assert_eq!(table.path(show, ()).unwrap(), "/late");
        assert!(message(table.path(index, ())).contains("no route for handler"));
    }

    fn entry(method: Method, uri: &str, handler: Option<HandlerId>) -> RouteEntry {
        RouteEntry::new(method, uri.to_string(), handler)
    }

    #[test]
    fn conflicts_reported_together() {
        let routes = AppRoutes::empty()
            .add_route(
                Routes::new()
                    .prefix("posts")
                    .get("/", index)
                    .get("/{id}", show),
            )
            .add_route(
                Routes::new()
                    .prefix("posts")
                    .get("/", other)
                    .put("/{slug}", comment),
            )
            .add_route(
                Routes::new()
                    .get("/files/{*rest}", files)
                    .add("/files/{*path}", post(other)),
            );
        let report = check(&routes.route_entries());
        let module = module_path!();
        assert_eq!(
            report.error_message(),
            format!(
                "route conflicts (3):\n  \
                 - GET /posts is routed 2 times: {module}::index, {module}::other\n  \
                 - /posts/{{slug}} (PUT {module}::comment) conflicts with /posts/{{id}} (GET \
                 {module}::show): one request matches both\n  \
                 - /files/{{*path}} (POST no handler identity) conflicts with /files/{{*rest}} \
                 (GET {module}::files): one request matches both"
            )
        );
    }

    #[cfg(loco_db)]
    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn conflicts_fail_the_boot_with_one_error_and_no_panic() {
        let routes = AppRoutes::empty().add_route(
            Routes::new()
                .get("/posts/{id}", show)
                .get("/posts/{slug}", comment)
                .get("/a", index)
                .get("/a", other),
        );
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let err = routes
            .to_router::<crate::tests_cfg::db::AppHook>(ctx, axum::Router::new())
            .unwrap_err()
            .to_string();
        assert!(err.starts_with("route conflicts (2):"), "{err}");
        assert!(err.contains("GET /a is routed 2 times"), "{err}");
        assert!(err.contains("/posts/{slug}"), "{err}");
    }

    #[test]
    fn warnings_for_duplicate_handler_and_wildcard() {
        let shown = HandlerId::of::<fn() -> u8>();
        let listed = HandlerId::of::<fn() -> u16>();
        let report = check(&[
            entry(Method::GET, "/posts/{id}", Some(shown)),
            entry(Method::GET, "/articles/{id}", Some(shown)),
            entry(Method::GET, "/posts", Some(listed)),
            entry(Method::GET, "/files/{*rest}", None),
            entry(Method::GET, "/files/new", None),
        ]);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.warnings.len(), 2, "{:?}", report.warnings);
        let block = report.warning_message();
        assert!(block.starts_with("suspicious routes (2):"), "{block}");
        assert!(
            block.contains("is routed at 2 paths (/posts/{id}, /articles/{id})"),
            "{block}"
        );
        assert!(
            block.contains("also matches the paths of /files/new;"),
            "{block}"
        );
        assert_eq!(report.notes.len(), 1);
        assert!(report.notes[0].starts_with("2 routes have no handler identity"));
    }

    #[test]
    fn a_root_catch_all_is_not_a_warning_and_long_lists_are_capped() {
        let mut entries = vec![entry(Method::GET, "/{*path}", None)];
        entries.extend((0..8).map(|n| entry(Method::GET, &format!("/page{n}"), None)));
        assert!(check(&entries).warnings.is_empty());

        let mut entries = vec![entry(Method::GET, "/docs/{*path}", None)];
        entries.extend((0..8).map(|n| entry(Method::GET, &format!("/docs/page{n}"), None)));
        let report = check(&entries);
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert!(
            report.warnings[0].contains("/docs/page4 and 3 more; the narrower route wins"),
            "{}",
            report.warnings[0]
        );
    }

    #[test]
    fn axum_07_segments_are_errors() {
        let report = check(&[
            entry(Method::GET, "/posts/:id", None),
            entry(Method::GET, "/files/*rest", None),
        ]);
        assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
        assert!(
            report.errors[0].contains("`:id` starts with `:`"),
            "{:?}",
            report.errors
        );
        assert!(
            report.errors[1].contains("`*rest` starts with `*`"),
            "{:?}",
            report.errors
        );
    }

    #[test]
    fn any_method_routes_are_in_the_table_and_the_check() {
        let routes = AppRoutes::empty().add_route(
            Routes::new()
                .add("/hook/{id}", axum::routing::any(other))
                .get("/hook/{slug}", show),
        );
        let entries = routes.route_entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].method.as_str(), "ANY");
        assert_eq!(entries[0].uri, "/hook/{id}");
        let report = check(&entries);
        assert_eq!(report.errors.len(), 1, "{:?}", report.errors);
        assert!(
            report.errors[0].contains("ANY no handler identity"),
            "{:?}",
            report.errors
        );
    }

    #[test]
    fn dot_segments_are_refused() {
        let table = table(&posts());
        assert!(message(table.path(show, ".")).contains("`.` or `..`"));
        assert!(message(table.path(show, "..")).contains("`.` or `..`"));
        // `.x` and `a..b` are ordinary names.
        assert_eq!(table.path(show, ".x").unwrap(), "/api/posts/.x");
        assert_eq!(table.path(show, "a..b").unwrap(), "/api/posts/a..b");
        for rest in ["a/../b", "./a", "a//b", "/a", "a/.."] {
            let err = message(table.path(files, [("id", "1"), ("rest", rest)]));
            assert!(err.contains("path segment"), "{rest}: {err}");
        }
        assert_eq!(
            table.path(files, [("id", "1"), ("rest", "dir/")]).unwrap(),
            "/api/posts/1/files/dir/"
        );
    }

    #[test]
    fn common_id_types_fill_a_param() {
        let table = table(&posts());
        let token = String::from("abc");
        let id = uuid::Uuid::nil();
        assert_eq!(table.path(show, token.as_str()).unwrap(), "/api/posts/abc");
        assert_eq!(table.path(show, id).unwrap(), format!("/api/posts/{id}"));
        assert_eq!(table.path(show, 7_usize).unwrap(), "/api/posts/7");
        assert_eq!(table.path(show, 7_i16).unwrap(), "/api/posts/7");
    }

    #[test]
    fn a_clean_route_set_reports_nothing() {
        let report = check(&AppRoutes::with_default_routes().route_entries());
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }
}
