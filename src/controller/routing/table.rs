//! The drawn routes, indexed: which route a request is ([`recognize`]) and
//! which URL a handler, a name or a record has ([`path`], [`url`],
//! [`path_named`], [`path_for`]).
//!
//! Rails keeps this in `ActionDispatch::Routing::RouteSet`; here the table is
//! built once from a [`RouteSet`](super::RouteSet) and shared by `Arc`. The
//! table of an app is built when it is first read, so a command that builds no
//! URL does not draw the routes.
//!
//! [`recognize`]: RouteTable::recognize
//! [`path`]: RouteTable::path
//! [`url`]: RouteTable::url
//! [`path_named`]: RouteTable::path_named
//! [`path_for`]: RouteTable::path_for

use std::{
    any::TypeId,
    collections::{BTreeMap, HashMap},
    sync::{Arc, OnceLock},
};

use axum::http::Method;
use regex::Regex;

use super::{
    compile::anchored,
    overlap::Shape,
    params::{fill, name_matches, PathArgs, PathParams},
    pattern::Segment,
    route::{Constraint, Endpoint, HandlerTarget},
    Pattern, Route, RouteSet,
};
#[cfg(loco_db)]
use crate::orm::ToParam;
use crate::{Error, Result};

/// Every route of the app, with the lookups over them. Cloning shares the
/// routes.
#[derive(Clone, Default)]
pub struct RouteTable(Arc<Table>);

type Draw = Box<dyn Fn() -> RouteSet + Send + Sync>;

#[derive(Default)]
struct Table {
    drawn: OnceLock<Inner>,
    /// What to draw when somebody reads the table, and the host of its URLs.
    /// None: `drawn` is filled, or the table is empty.
    draw: Option<(Draw, String)>,
}

#[derive(Clone, Default)]
struct Inner {
    routes: Vec<Route>,
    /// The route's constraints, compiled, in route order.
    regexes: Vec<Vec<(String, Regex)>>,
    by_handler: HashMap<TypeId, Vec<usize>>,
    by_name: HashMap<String, usize>,
    /// Model type to the handler `path_for` links it to.
    #[cfg_attr(not(loco_db), allow(dead_code))]
    by_type: HashMap<TypeId, TypeId>,
    /// Pattern to the routes drawn at it, in drawing order.
    matcher: matchit::Router<Vec<usize>>,
    host: String,
}

/// A request line the table knows: the route and the values its path holds.
#[derive(Debug, Clone)]
pub struct Recognized<'a> {
    route: &'a Route,
    params: Vec<(String, String)>,
}

impl<'a> Recognized<'a> {
    /// The route that answers.
    #[must_use]
    pub fn route(&self) -> &'a Route {
        self.route
    }

    /// The path's parameters, decoded, then the route's defaults, in order.
    #[must_use]
    pub fn params(&self) -> &[(String, String)] {
        &self.params
    }

    /// One parameter by name.
    #[must_use]
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// `controller#action`, as `cargo loco routes` prints it.
    #[must_use]
    pub fn to_action(&self) -> String {
        self.route.to_action()
    }
}

impl RouteTable {
    /// The table of `routes`, with the set-wide name prefix, layers,
    /// constraints and defaults on every route.
    #[must_use]
    pub fn from_routes(routes: &RouteSet) -> Self {
        let mut inner = Self::new(routes.clone().into_routes()).into_inner();
        inner.by_type.extend(routes.linked().iter().copied());
        Self::of(inner)
    }

    /// The table of `routes`, in drawing order.
    #[must_use]
    pub fn new(routes: Vec<Route>) -> Self {
        let mut inner = Inner {
            regexes: routes.iter().map(compiled).collect(),
            ..Inner::default()
        };
        let mut at: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, route) in routes.iter().enumerate() {
            if let Some(id) = route.handler_id() {
                inner.by_handler.entry(id).or_default().push(i);
            }
            if let Some(name) = route.route_name() {
                // The first route to a name keeps it, as in Rails.
                inner.by_name.entry(name.to_string()).or_insert(i);
            }
            for key in match_keys(route) {
                at.entry(key).or_default().push(i);
            }
        }
        for (key, members) in at {
            // A pattern the matcher refuses (two parameter names at one
            // place) is reported by the route check; it is left out here.
            let _ = inner.matcher.insert(key, members);
        }
        inner.routes = routes;
        Self::of(inner)
    }

    /// The table of what `draw` draws, with `host` as in
    /// [`with_host`](Self::with_host). It is drawn when it is first read.
    pub(crate) fn lazy(draw: impl Fn() -> RouteSet + Send + Sync + 'static, host: String) -> Self {
        Self(Arc::new(Table {
            drawn: OnceLock::new(),
            draw: Some((Box::new(draw), host)),
        }))
    }

    fn of(inner: Inner) -> Self {
        Self(Arc::new(Table {
            drawn: OnceLock::from(inner),
            draw: None,
        }))
    }

    fn inner(&self) -> &Inner {
        self.0.drawn.get_or_init(|| match &self.0.draw {
            Some((draw, host)) => Self::from_routes(&draw()).with_host(host).into_inner(),
            None => Inner::default(),
        })
    }

    fn into_inner(self) -> Inner {
        self.inner();
        match Arc::try_unwrap(self.0) {
            Ok(table) => table.drawn.into_inner().unwrap_or_default(),
            Err(shared) => shared.drawn.get().cloned().unwrap_or_default(),
        }
    }

    /// The same table with `host` (`http://localhost:5150`) in front of the
    /// paths [`url`](Self::url) builds.
    #[must_use]
    pub fn with_host(self, host: impl Into<String>) -> Self {
        let mut inner = self.into_inner();
        inner.host = host.into().trim_end_matches('/').to_string();
        Self::of(inner)
    }

    /// Links records of type `M` to `handler`, so
    /// [`path_for(&post)`](Self::path_for) knows where a `Post` lives. Rails
    /// infers `post_path(post)` from the class; Rust has no such inference.
    #[cfg(loco_db)]
    #[must_use]
    pub fn resolve<M, H, T>(self, _handler: H) -> Self
    where
        M: 'static,
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        let mut inner = self.into_inner();
        inner.by_type.insert(TypeId::of::<M>(), TypeId::of::<H>());
        Self::of(inner)
    }

    /// Fails when the routes cannot be served, with every reason.
    pub(crate) fn check(&self) -> Result<()> {
        super::compile::check(self.routes()).into_result().map(drop)
    }

    // ---- reading ----

    /// Every route, in drawing order.
    #[must_use]
    pub fn routes(&self) -> &[Route] {
        &self.inner().routes
    }

    /// The number of routes.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner().routes.len()
    }

    /// Whether no route is drawn.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.inner().routes.is_empty()
    }

    /// The route named `name`.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Route> {
        self.inner()
            .by_name
            .get(name)
            .map(|&i| &self.inner().routes[i])
    }

    // ---- recognizing ----

    /// The route that answers `method` at `path`, with the values the path
    /// holds: Rails' `recognize_path`. A route with constraints answers only
    /// when they pass; request constraints (a closure over the request) are
    /// not applied, there is no request. The most specific route wins, and of
    /// one path the first in drawing order, as when the app runs.
    #[must_use]
    pub fn recognize(&self, method: &Method, path: &str) -> Option<Recognized<'_>> {
        let path = path.split(['?', '#']).next().unwrap_or(path);
        // `/posts/` is `/posts`, unless the slash belongs to a glob or a mount.
        let found = path
            .strip_suffix('/')
            .and_then(|path| self.inner().matcher.at(path).ok())
            .filter(|found| {
                found.value.iter().all(|&i| {
                    let route = &self.inner().routes[i];
                    !matches!(route.endpoint(), Endpoint::Mount(_))
                        && !matches!(route.path().segments().last(), Some(Segment::Glob(_)))
                })
            })
            .or_else(|| self.inner().matcher.at(path).ok())?;
        let values: Vec<(String, String)> = found
            .params
            .iter()
            .map(|(name, value)| (name.to_string(), decode(value)))
            .collect();
        if let Some(recognized) = self.first_passing(method, found.value, values) {
            return Some(recognized);
        }
        // As the app runs: the next route that matches, the most specific first.
        let routes = &self.inner().routes;
        let shapes: Vec<Shape<'_>> = routes.iter().map(Shape::of).collect();
        let mut others: Vec<usize> = (0..routes.len())
            .filter(|i| !found.value.contains(i) && values_in(&routes[*i], path).is_some())
            .collect();
        others.sort_by(|a, b| shapes[*a].specificity(&shapes[*b]));
        others
            .chunk_by(|a, b| routes[*a].path() == routes[*b].path())
            .find_map(|at| self.first_passing(method, at, values_in(&routes[at[0]], path)?))
    }

    /// The first of the routes `at` that takes `method` and the `values` of its path.
    fn first_passing(
        &self,
        method: &Method,
        at: &[usize],
        values: Vec<(String, String)>,
    ) -> Option<Recognized<'_>> {
        // A named verb comes before `any`, unless a constraint has them tried in order.
        let in_order = |&i: &usize| !self.inner().routes[i].constraints().is_empty();
        let named = |&i: &usize| !self.inner().routes[i].verbs().is_any();
        let mut at = at.to_vec();
        if !at.iter().any(in_order) {
            at.sort_by_key(|i| !named(i));
        }
        let i = at.into_iter().find(|&i| {
            self.inner().routes[i].verbs().allows(method)
                && self.inner().regexes[i].iter().all(|(name, regex)| {
                    values
                        .iter()
                        .find(|(key, _)| key == name)
                        .is_some_and(|(_, value)| regex.is_match(value))
                })
        })?;
        let route = &self.inner().routes[i];
        let mut params: Vec<(String, String)> = values
            .into_iter()
            .filter(|(name, _)| !name.starts_with("__"))
            .collect();
        for (name, value) in route.default_params() {
            if !params.iter().any(|(key, _)| key == name) {
                params.push(((*name).to_string(), (*value).to_string()));
            }
        }
        Some(Recognized { route, params })
    }

    // ---- generating ----

    /// The path of the route `handler` answers, its `{params}` filled:
    /// `path(posts::show, &post)` is `/posts/42`.
    ///
    /// # Errors
    ///
    /// When the handler is routed nowhere, or at two paths (use
    /// [`path_named`](Self::path_named)), or `params` does not fit the path.
    pub fn path<H, T>(&self, handler: H, params: impl PathParams) -> Result<String>
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        let target = HandlerTarget::of(handler);
        self.path_of(target.id(), target.type_name(), params.into_path_args())
    }

    /// [`path`](Self::path) with the configured host in front.
    ///
    /// # Errors
    ///
    /// The errors of [`path`](Self::path).
    pub fn url<H, T>(&self, handler: H, params: impl PathParams) -> Result<String>
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        Ok(format!(
            "{}{}",
            self.inner().host,
            self.path(handler, params)?
        ))
    }

    /// The path of the route named `name` (`post`, `new_post_comment`).
    ///
    /// # Errors
    ///
    /// When no route has that name, or `params` does not fit the path.
    pub fn path_named(&self, name: &str, params: impl PathParams) -> Result<String> {
        let route = self
            .find(name)
            .ok_or_else(|| Error::Message(format!("no route is named `{name}`{}", self.hint())))?;
        fill_route(route, params.into_path_args())
    }

    /// [`path_named`](Self::path_named) with the configured host in front.
    ///
    /// # Errors
    ///
    /// The errors of [`path_named`](Self::path_named).
    pub fn url_named(&self, name: &str, params: impl PathParams) -> Result<String> {
        Ok(format!(
            "{}{}",
            self.inner().host,
            self.path_named(name, params)?
        ))
    }

    /// Where `record` lives: the route linked to its type with
    /// [`resolve`](Self::resolve), filled with the record's `to_param`.
    ///
    /// # Errors
    ///
    /// When the type is not linked to a route, or the route has more than
    /// one parameter.
    #[cfg(loco_db)]
    pub fn path_for<M: ToParam + 'static>(&self, record: &M) -> Result<String> {
        let handler = self
            .inner()
            .by_type
            .get(&TypeId::of::<M>())
            .ok_or_else(|| {
                Error::Message(format!(
                    "no route is linked to `{}`; link it with `routes.resolve::<{}, _>(handler)`",
                    std::any::type_name::<M>(),
                    std::any::type_name::<M>()
                        .rsplit("::")
                        .next()
                        .unwrap_or("Model")
                ))
            })?;
        self.path_of(
            *handler,
            std::any::type_name::<M>(),
            PathArgs::positional(record.to_param()),
        )
    }

    /// Like [`path`](Self::path), with the handler given by name: the full
    /// type name or any `::` suffix of it (`posts::show`, `show`). A name no
    /// handler has is looked up as a route name (`post`). This is what the
    /// Tera function `path(to="posts::show", id=1)` calls; in Rust prefer
    /// [`path`](Self::path), which the compiler checks.
    ///
    /// # Errors
    ///
    /// When no handler or route, or more than one handler, has that name,
    /// plus the errors of [`path`](Self::path).
    pub fn path_by_name(&self, name: &str, params: &BTreeMap<String, String>) -> Result<String> {
        let args = PathArgs::named(params.iter().map(|(key, value)| (key.as_str(), value)));
        let mut candidates: Vec<(TypeId, &'static str)> = Vec::new();
        for route in &self.inner().routes {
            if let Endpoint::Handler(target) = route.endpoint()
                && name_matches(target.type_name(), name)
                && !candidates.iter().any(|(seen, _)| *seen == target.id())
            {
                candidates.push((target.id(), target.type_name()));
            }
        }
        match candidates.as_slice() {
            [] => self.find(name).map_or_else(
                || {
                    Err(Error::Message(format!(
                        "no route runs a handler named `{name}`, and no route has that name{}",
                        self.hint()
                    )))
                },
                |route| fill_route(route, args),
            ),
            [(id, full)] => self.path_of(*id, full, args),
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

    fn path_of(&self, id: TypeId, name: &str, args: PathArgs) -> Result<String> {
        let routes = self.inner().by_handler.get(&id).ok_or_else(|| {
            Error::Message(format!(
                "no route runs the handler `{name}`{}. Only routes drawn with a verb method \
                 (`routes.get(path, handler)`, `resources!`) are known by handler",
                self.hint()
            ))
        })?;
        let mut distinct: Vec<&Route> = Vec::new();
        for &i in routes {
            let route = &self.inner().routes[i];
            if !distinct.iter().any(|seen| seen.path() == route.path()) {
                distinct.push(route);
            }
        }
        match distinct.as_slice() {
            [route] => fill_route(route, args),
            several => Err(Error::Message(format!(
                "the handler `{name}` is routed at {} paths ({}); name one and use \
                 `path_named`",
                several.len(),
                several
                    .iter()
                    .map(|route| format!("`{}`", route.path()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    fn hint(&self) -> &'static str {
        if self.inner().routes.is_empty() {
            " (the route table is empty: it is filled when the app boots)"
        } else {
            ""
        }
    }
}

impl std::fmt::Debug for RouteTable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.inner().routes.iter().map(|r| r.path().as_str()))
            .finish()
    }
}

fn fill_route(route: &Route, args: PathArgs) -> Result<String> {
    fill(route.path().as_str(), args)
}

fn compiled(route: &Route) -> Vec<(String, Regex)> {
    route
        .constraints()
        .iter()
        .filter_map(|constraint| match constraint {
            Constraint::Param { name, regex } => {
                anchored(regex).ok().map(|regex| (name.to_string(), regex))
            }
            Constraint::Subdomain(_) | Constraint::Request(_) => None,
        })
        .collect()
}

/// The patterns a route answers at. A mount answers at its path and under
/// it.
fn match_keys(route: &Route) -> Vec<String> {
    let path: &Pattern = route.path();
    match route.endpoint() {
        Endpoint::Mount(_) => {
            let base = path.as_str().trim_end_matches('/');
            vec![
                if base.is_empty() {
                    "/".into()
                } else {
                    base.to_string()
                },
                format!("{base}/{{*__rest}}"),
            ]
        }
        _ => vec![path.as_str().to_string()],
    }
}

/// The values `path` holds when `route` matches it.
fn values_in(route: &Route, path: &str) -> Option<Vec<(String, String)>> {
    let mount = matches!(route.endpoint(), Endpoint::Mount(_));
    let mut rest = path.strip_prefix('/').unwrap_or(path);
    let mut values = Vec::new();
    for segment in route.path().segments() {
        if let Segment::Glob(name) = segment {
            values.push((name.clone(), decode(rest)));
            return (!rest.is_empty()).then_some(values);
        }
        let (piece, after) = rest.split_once('/').unwrap_or((rest, ""));
        match segment {
            Segment::Static(text) if text == piece => {}
            Segment::Param(name) if !piece.is_empty() => values.push((name.clone(), decode(piece))),
            _ => return None,
        }
        rest = after;
    }
    (mount || rest.is_empty()).then_some(values)
}

/// Percent-decodes a path value; bytes that are not UTF-8 are replaced.
pub fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
            if let Some(byte) = hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(all(test, loco_db))]
mod tests {
    use super::*;
    use crate::controller::routing::RouteSet;

    mod controllers {
        pub mod posts {
            pub async fn index() -> &'static str {
                ""
            }
            pub async fn show() -> &'static str {
                ""
            }
            pub async fn update() -> &'static str {
                ""
            }
            pub async fn archive() -> &'static str {
                ""
            }
        }
        pub mod comments {
            pub async fn show() -> &'static str {
                ""
            }
        }
        pub async fn nowhere() -> &'static str {
            ""
        }
    }
    use controllers::{comments, posts};

    #[loco_orm::model(crate = loco_orm, table_name = "table_posts")]
    pub struct Post {
        pub id: loco_orm::Id<Post>,
        pub title: String,
    }

    #[allow(non_snake_case)]
    fn Post(id: i64) -> Post {
        Post {
            id: id.into(),
            title: String::new(),
        }
    }

    fn table() -> RouteTable {
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index).name("posts");
        routes
            .get("/posts/{id}", posts::show)
            .name("post")
            .constraint("id", r"\d+");
        routes.put("/posts/{id}", posts::update);
        routes.patch("/posts/{id}", posts::update);
        routes.get("/posts/{id}/comments/{comment_id}", comments::show);
        routes.get("/posts/new", posts::archive).name("new_post");
        routes.get("/a", posts::archive);
        routes.get("/b", posts::archive);
        routes
            .get("/files/{*path}", posts::archive)
            .name("files")
            .defaults([("format", "bin")]);
        RouteTable::from_routes(&routes).with_host("http://localhost:5150/")
    }

    #[test]
    fn a_lazy_table_draws_its_routes_once_and_not_before_it_is_read() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static DRAWN: AtomicUsize = AtomicUsize::new(0);
        async fn about() {}
        let table = RouteTable::lazy(
            || {
                DRAWN.fetch_add(1, Ordering::SeqCst);
                let mut routes = RouteSet::new();
                routes.get("/about", about);
                routes
            },
            "http://localhost:5150/".to_string(),
        );
        let clone = table.clone();
        assert_eq!(DRAWN.load(Ordering::SeqCst), 0);
        assert_eq!(table.url(about, ()).unwrap(), "http://localhost:5150/about");
        assert_eq!(clone.len(), 1);
        assert_eq!(DRAWN.load(Ordering::SeqCst), 1);
        // A changed copy leaves the shared table as it was.
        let other = clone.with_host("https://example.com");
        assert_eq!(other.url(about, ()).unwrap(), "https://example.com/about");
        assert_eq!(table.url(about, ()).unwrap(), "http://localhost:5150/about");
    }

    #[test]
    fn recognizes_by_verb_path_and_constraint() {
        let table = table();
        let hit = table.recognize(&Method::GET, "/posts/7").unwrap();
        assert_eq!(hit.to_action(), "posts#show");
        assert_eq!(hit.param("id"), Some("7"));
        assert_eq!(
            table
                .recognize(&Method::PATCH, "/posts/7")
                .unwrap()
                .route()
                .action(),
            "update"
        );
        // the constraint fails, so no route answers
        assert!(table.recognize(&Method::GET, "/posts/abc").is_none());
        // a verb nobody drew
        assert!(table.recognize(&Method::DELETE, "/posts/7").is_none());
        assert!(table.recognize(&Method::GET, "/nope").is_none());
        // the more specific static path wins over `{id}`
        assert_eq!(
            table
                .recognize(&Method::GET, "/posts/new")
                .unwrap()
                .route()
                .route_name(),
            Some("new_post")
        );
        // query strings are not part of the path
        assert_eq!(
            table
                .recognize(&Method::GET, "/posts?page=2")
                .unwrap()
                .route()
                .action(),
            "index"
        );
        let nested = table
            .recognize(&Method::GET, "/posts/1/comments/9")
            .unwrap();
        assert_eq!(
            nested.params(),
            &[("id".into(), "1".into()), ("comment_id".into(), "9".into())]
        );
    }

    #[test]
    fn recognizes_a_trailing_slash() {
        let table = table();
        let hit = table.recognize(&Method::GET, "/posts/7/").unwrap();
        assert_eq!(hit.param("id"), Some("7"));
        assert!(table.recognize(&Method::GET, "/posts/?page=2").is_some());
        assert!(table.recognize(&Method::GET, "/posts//").is_none());
        let hit = table.recognize(&Method::GET, "/files/a/").unwrap();
        assert_eq!(hit.param("path"), Some("a/"));
    }

    #[test]
    fn recognizes_globs_decoded_values_and_defaults() {
        let table = table();
        let hit = table.recognize(&Method::GET, "/files/a%20b/c.txt").unwrap();
        assert_eq!(hit.param("path"), Some("a b/c.txt"));
        assert_eq!(hit.param("format"), Some("bin"));
    }

    #[test]
    fn builds_paths_from_handlers_records_and_names() {
        let table = table().resolve::<Post, _, _>(posts::show);
        assert_eq!(table.path(posts::index, ()).unwrap(), "/posts");
        assert_eq!(table.path(posts::show, 7).unwrap(), "/posts/7");
        assert_eq!(table.path(posts::show, &Post(42)).unwrap(), "/posts/42");
        assert_eq!(table.path(posts::show, "a b").unwrap(), "/posts/a%20b");
        assert_eq!(table.path_for(&Post(5)).unwrap(), "/posts/5");
        assert_eq!(table.path_named("post", 3).unwrap(), "/posts/3");
        assert_eq!(
            table.url(posts::show, 3).unwrap(),
            "http://localhost:5150/posts/3"
        );
        assert_eq!(
            table.url_named("posts", ()).unwrap(),
            "http://localhost:5150/posts"
        );
        assert_eq!(
            table
                .path(comments::show, [("id", 1), ("comment_id", 2)])
                .unwrap(),
            "/posts/1/comments/2"
        );
        // PUT and PATCH at one path are not ambiguous
        assert_eq!(table.path(posts::update, 1).unwrap(), "/posts/1");
    }

    #[test]
    fn an_app_links_a_model_to_its_route() {
        let unlinked = table().path_for(&Post(5)).unwrap_err().to_string();
        assert!(
            unlinked.contains("`routes.resolve::<Post, _>(handler)`"),
            "{unlinked}"
        );
        let mut routes = RouteSet::new();
        routes.namespace("api", |api| {
            api.get("/posts/{id}", posts::show);
            api.resolve::<Post, _>(posts::show);
        });
        let table = RouteTable::from_routes(
            &routes.with_framework_routes(&crate::environment::Environment::Development),
        );
        assert_eq!(table.path_for(&Post(5)).unwrap(), "/api/posts/5");
    }

    #[test]
    fn wrong_arguments_are_errors_not_panics() {
        let table = table();
        assert!(table.path(posts::show, ()).is_err());
        assert!(table.path(posts::index, 1).is_err());
        assert!(table.path(comments::show, 1).is_err());
        assert!(table.path(controllers::nowhere, ()).is_err());
        assert!(table.path_named("missing", ()).is_err());
        assert!(table.path_for(&Post(1)).is_err());
        assert!(table.path(posts::show, "..").is_err());
    }

    #[test]
    fn a_handler_at_two_paths_names_both() {
        let table = table();
        let err = table.path(posts::archive, ()).unwrap_err().to_string();
        assert!(err.contains("`/a`") && err.contains("`/b`"), "{err}");
        assert!(err.contains("path_named"), "{err}");
    }

    #[test]
    fn mounts_answer_under_their_path() {
        let mut routes = RouteSet::new();
        routes.mount("/admin", axum::Router::new());
        let table = RouteTable::from_routes(&routes);
        assert!(table.recognize(&Method::GET, "/admin").is_some());
        assert!(table.recognize(&Method::POST, "/admin/users/1").is_some());
        assert!(table.recognize(&Method::GET, "/administrators").is_none());
    }
}
