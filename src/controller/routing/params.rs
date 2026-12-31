//! Filling a route's `{params}`: what [`path`] accepts, and the path it
//! builds.
//!
//! ```rust,ignore (needs an app)
//! // `posts::show` is the handler fn itself, so renaming it breaks this line
//! // at compile time
//! let to = path(posts::show, &post)?;                            // "/posts/42"
//! let to = path(tags::show, [("post_id", 1), ("tag", "rust")])?; // named
//! let abs = ctx.url_for(posts::show, &post)?;                    // with the host
//! ```

use std::{
    collections::BTreeMap,
    fmt::{Display, Write as _},
};

use crate::{controller::scope, Error, Result};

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
/// - a single id (an integer, `&str`, `String`, `Uuid`, a model's `Id`, or
///   `&model`) for a route with exactly one;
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

#[cfg(loco_db)]
impl<M, K: Display> PathParams for crate::orm::Id<M, K> {
    fn into_path_args(self) -> PathArgs {
        PathArgs::positional(self)
    }
}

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
pub(super) fn fill(uri: &str, args: PathArgs) -> Result<String> {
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
pub(super) fn name_matches(full: &str, name: &str) -> bool {
    full == name
        || full
            .strip_suffix(name)
            .is_some_and(|head| head.ends_with("::"))
}

/// The path of the route `handler` answers, with its `{params}` filled.
///
/// ```rust,ignore (needs an app)
/// let to = path(posts::show, &post)?;                          // "/posts/42"
/// let to = path(tags::show, [("post_id", 1), ("tag", "rust")])?; // by name
/// let to = path(posts::index, ())?;                            // no params
/// format::redirect(&path(posts::show, &post)?)
/// ```
///
/// `handler` is the handler fn itself, so a renamed or removed handler is a
/// compile error here rather than a dead link.
///
/// This reads the app's route table from the request, job or task that is
/// running (a test's block too). In code that runs in none of them use
/// [`AppContext::path`](crate::app::AppContext::path) or
/// [`AppContext::url_for`](crate::app::AppContext::url_for).
///
/// # Errors
///
/// Outside a request, job or task, and the errors of
/// [`RouteTable::path`](super::RouteTable::path).
pub fn path<H, T>(handler: H, params: impl PathParams) -> Result<String>
where
    H: crate::controller::routing::RouteHandler<T>,
    T: 'static,
{
    scope::routes()
        .ok_or_else(|| {
            Error::Message(
                "path() reads the route table of the request, job or task that is running, and \
                 there is none here; use ctx.path(..) or ctx.url_for(..)"
                    .to_string(),
            )
        })?
        .path(handler, params)
}

/// The Tera side of [`path`].
pub mod tera_functions {
    use std::collections::BTreeMap;

    use tera::{Kwargs, State, TeraResult, Value};

    use crate::controller::scope;

    /// `path(to="posts::show", id=post.id)`: the path of the route the
    /// handler `posts::show` answers, or of the route named `to`. Every other
    /// argument fills the `{param}` of that name.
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
                "path() needs the request, job or task that is running; when rendering elsewhere, \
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
    use std::collections::BTreeMap;

    use super::*;
    use crate::controller::routing::{RouteSet, RouteTable};

    mod posts {
        pub async fn index() -> &'static str {
            ""
        }
        pub async fn show() -> &'static str {
            ""
        }
        pub async fn comment() -> &'static str {
            ""
        }
        pub async fn files() -> &'static str {
            ""
        }
        pub mod admin {
            pub async fn show() -> &'static str {
                ""
            }
        }
    }
    use posts::{comment, files, index, show};

    fn table() -> RouteTable {
        let mut routes = RouteSet::new();
        routes.scope("/api/posts", |posts| {
            posts.get("/", index);
            posts.get("/{id}", show).name("post");
            posts.get("/{id}/comments/{comment_id}", comment);
            posts.get("/{id}/files/{*rest}", files);
        });
        RouteTable::from_routes(&routes)
    }

    fn message<T: std::fmt::Debug>(result: Result<T>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn positional_and_named_params() {
        let table = table();
        assert_eq!(table.path(index, ()).unwrap(), "/api/posts");
        assert_eq!(table.path(show, 42).unwrap(), "/api/posts/42");
        assert_eq!(table.path(show, "a-slug").unwrap(), "/api/posts/a-slug");
        assert_eq!(table.path(show, [("id", 42)]).unwrap(), "/api/posts/42");
        let pairs = [("comment_id", "9"), ("id", "1")];
        assert_eq!(
            table.path(comment, &pairs[..]).unwrap(),
            "/api/posts/1/comments/9"
        );
    }

    #[test]
    fn common_id_types_fill_a_param() {
        let table = table();
        let id = uuid::Uuid::nil();
        assert_eq!(
            table.path(show, id).unwrap(),
            "/api/posts/00000000-0000-0000-0000-000000000000"
        );
        assert_eq!(table.path(show, 7usize).unwrap(), "/api/posts/7");
        assert_eq!(table.path(show, 7i16).unwrap(), "/api/posts/7");
        #[cfg(loco_db)]
        assert_eq!(
            table.path(show, crate::orm::Id::<()>::new(7)).unwrap(),
            "/api/posts/7"
        );
    }

    #[test]
    fn missing_or_extra_params_are_errors() {
        let table = table();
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
        let table = table();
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
    fn dot_and_empty_segments_are_refused() {
        // A browser resolves `/posts/../` before it sends it, so the link
        // would lead somewhere else.
        let table = table();
        for bad in [".", ".."] {
            assert!(table.path(show, bad).is_err(), "{bad}");
        }
        for bad in ["a/../b", "../b", "a/..", "/a", "a//b"] {
            assert!(
                table.path(files, [("id", "1"), ("rest", bad)]).is_err(),
                "{bad}"
            );
        }
        assert_eq!(
            table.path(files, [("id", "1"), ("rest", "a/")]).unwrap(),
            "/api/posts/1/files/a/"
        );
    }

    #[test]
    fn an_empty_table_says_why() {
        assert!(message(RouteTable::default().path(show, 1)).contains("the route table is empty"));
    }

    #[test]
    fn path_outside_a_scope_points_at_the_context() {
        assert!(message(path(show, 1)).contains("ctx.url_for"));
    }

    #[test]
    fn a_name_is_a_handler_suffix_or_a_route_name() {
        let mut routes = RouteSet::new();
        routes.get("/posts/{id}", show).name("post");
        routes.get("/admin/{id}", posts::admin::show);
        let table = RouteTable::from_routes(&routes);
        let id = BTreeMap::from([("id".to_string(), "7".to_string())]);
        assert_eq!(table.path_by_name("posts::show", &id).unwrap(), "/posts/7");
        assert_eq!(table.path_by_name("admin::show", &id).unwrap(), "/admin/7");
        assert_eq!(table.path_by_name("post", &id).unwrap(), "/posts/7");
        // A suffix starts at a `::`: `how` is not `show`.
        assert!(message(table.path_by_name("how", &id)).contains("named `how`"));
        let err = message(table.path_by_name("show", &id));
        assert!(err.contains("names 2 handlers"), "{err}");
        assert!(err.contains("admin::show"), "{err}");
    }
}
