//! [`Resources`]: Rails' `resources :posts` and `resource :profile`, drawn
//! into a [`RouteSet`] with Rails' paths, verbs and names.

use std::{borrow::Cow, collections::HashSet, sync::Arc};

use axum::http::request::Parts;

use super::{
    pattern::Pattern,
    route::{Constraint, LayerFn, Route},
    set::RouteSet,
    verbs::Verbs,
};

/// The seven standard actions, in the order Rails draws them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Action {
    Index,
    Create,
    New,
    Edit,
    Show,
    Update,
    Destroy,
}

/// The segments of the `new` and `edit` paths: Rails'
/// `path_names: { new: "nuevo" }`.
///
/// ```rust
/// # use loco_rs::controller::{PathNames, Resources};
/// let names = PathNames { new: "nuevo", edit: "editar" };
/// let mut posts = Resources::plural("posts");
/// posts.path_names(names);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathNames {
    /// The form for a new record: `/posts/new`.
    pub new: &'static str,
    /// The form for an existing one: `/posts/{id}/edit`.
    pub edit: &'static str,
}

impl Default for PathNames {
    fn default() -> Self {
        Self {
            new: "new",
            edit: "edit",
        }
    }
}

/// Extra routes of a resource, drawn by [`Resources::member`] and
/// [`Resources::collection`]. Paths are relative to the member
/// (`/posts/{id}/publish`) or the collection (`/posts/search`).
#[derive(Clone, Default)]
pub struct Extras {
    routes: Vec<Route>,
}

macro_rules! extra_verb {
    ($(#[$doc:meta])* $method:ident, $verbs:expr) => {
        $(#[$doc])*
        #[track_caller]
        pub fn $method<H, T>(&mut self, path: &str, handler: H) -> &mut Route
        where
            H: crate::controller::routing::RouteHandler<T>,
            T: 'static,
        {
            self.add($verbs, path, handler)
        }
    };
}

impl Extras {
    extra_verb!(
        /// `GET path` runs `handler`.
        get,
        Verbs::GET
    );
    extra_verb!(
        /// `POST path` runs `handler`.
        post,
        Verbs::POST
    );
    extra_verb!(
        /// `PUT path` runs `handler`.
        put,
        Verbs::PUT
    );
    extra_verb!(
        /// `PATCH path` runs `handler`.
        patch,
        Verbs::PATCH
    );
    extra_verb!(
        /// `DELETE path` runs `handler`.
        delete,
        Verbs::DELETE
    );

    #[track_caller]
    fn add<H, T>(&mut self, verbs: Verbs, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.routes.push(Route::handler(verbs, path, handler));
        let last = self.routes.len() - 1;
        &mut self.routes[last]
    }
}

/// A resource: Rails' `resources :posts`, with its standard actions, extra
/// member and collection routes, and nested resources.
///
/// Build one with [`resources!`](crate::resources) (plural) or
/// [`resource!`](crate::resource) (singular), which list the actions from
/// the controller module, then draw it with [`RouteSet::resources`]:
///
/// ```rust
/// use loco_rs::prelude::*;
/// # mod posts {
/// #     use loco_rs::prelude::*;
/// #     pub async fn index() -> &'static str { "" }
/// #     pub async fn show() -> &'static str { "" }
/// #     pub async fn publish() -> &'static str { "" }
/// # }
/// # mod comments { pub async fn index() -> &'static str { "" } pub async fn create() -> &'static str { "" } }
///
/// let mut routes = RouteSet::new();
/// routes.resources(
///     resources!(posts, only: [index, show])
///         .param("slug")
///         .member(|m| {
///             m.post("publish", posts::publish);
///         })
///         .nest(resources!(comments, only: [index, create])),
/// );
/// let paths: Vec<_> = routes.entries().iter().map(|r| r.path().as_str().to_string()).collect();
/// assert!(paths.contains(&"/posts/{slug}/publish".to_string()));
/// assert!(paths.contains(&"/posts/{post_slug}/comments".to_string()));
/// ```
///
/// Names follow Rails: `posts`, `post`, `new_post`, `edit_post`; a nested
/// resource uses its parent's singular (`post_comments`); `member` and
/// `collection` routes are `publish_post` and `search_posts`.
#[derive(Clone, Default)]
pub struct Resources {
    name: String,
    singular: bool,
    path: Option<Cow<'static, str>>,
    param: Option<&'static str>,
    path_names: PathNames,
    actions: Vec<(Action, Route)>,
    members: Vec<Route>,
    collections: Vec<Route>,
    nested: Vec<Self>,
    shallow: bool,
    layers: Vec<LayerFn>,
    param_constraints: Vec<(Cow<'static, str>, Cow<'static, str>)>,
    request_constraints: Vec<Constraint>,
    defaults: Vec<(&'static str, &'static str)>,
}

macro_rules! action_method {
    ($(#[$doc:meta])* $method:ident, $action:expr, $verbs:expr) => {
        $(#[$doc])*
        #[track_caller]
        pub fn $method<H, T>(&mut self, handler: H) -> &mut Self
        where
            H: crate::controller::routing::RouteHandler<T>,
            T: 'static,
        {
            self.actions
                .push(($action, Route::handler($verbs, "/", handler)));
            self
        }
    };
}

impl Resources {
    /// A plural resource named `name` (`"posts"`; a path such as
    /// `"api::posts"` uses its last segment). It has no actions yet; add
    /// them with [`index`](Self::index), [`show`](Self::show) and the
    /// others, or let [`resources!`](crate::resources) do it.
    #[must_use]
    pub fn plural(name: &str) -> Self {
        Self::build(name, false)
    }

    /// A singular resource named `name` (`"profile"`): one per user or per
    /// parent, so no `{id}` and no `index`.
    #[must_use]
    pub fn singular(name: &str) -> Self {
        Self::build(name, true)
    }

    fn build(name: &str, singular: bool) -> Self {
        let name: String = name.chars().filter(|c| !c.is_whitespace()).collect();
        let name = name.rsplit("::").next().unwrap_or_default().to_string();
        Self {
            name,
            singular,
            ..Self::default()
        }
    }

    action_method!(
        /// `GET /posts`: the list.
        index,
        Action::Index,
        Verbs::GET
    );
    action_method!(
        /// `POST /posts`: creates one.
        create,
        Action::Create,
        Verbs::POST
    );
    action_method!(
        /// `GET /posts/new`: the form for a new one.
        new,
        Action::New,
        Verbs::GET
    );
    action_method!(
        /// `GET /posts/{id}/edit`: the form to change one.
        edit,
        Action::Edit,
        Verbs::GET
    );
    action_method!(
        /// `GET /posts/{id}`: shows one.
        show,
        Action::Show,
        Verbs::GET
    );
    action_method!(
        /// `PATCH` and `PUT /posts/{id}`: changes one.
        update,
        Action::Update,
        Verbs::PUT | Verbs::PATCH
    );
    action_method!(
        /// `DELETE /posts/{id}`: removes one.
        destroy,
        Action::Destroy,
        Verbs::DELETE
    );

    /// Names the resource's routes after `name` instead of the module's:
    /// Rails' `as:`. The path is unchanged; see [`path`](Self::path).
    pub fn name(&mut self, name: &str) -> &mut Self {
        self.name = name.to_string();
        self
    }

    /// Serves the resource under `/{path}`: Rails' `path: "articles"`.
    pub fn path(&mut self, path: impl Into<Cow<'static, str>>) -> &mut Self {
        self.path = Some(path.into());
        self
    }

    /// Keys the member routes by `{param}` instead of `{id}`: Rails'
    /// `param: :slug`. Nested resources see it as `{post_slug}`.
    pub fn param(&mut self, param: &'static str) -> &mut Self {
        self.param = Some(param);
        self
    }

    /// Renames the `new` and `edit` path segments.
    pub fn path_names(&mut self, names: PathNames) -> &mut Self {
        self.path_names = names;
        self
    }

    /// Draws nested resources' member routes at the top (`/comments/{id}`)
    /// and keeps only their collection routes under this one
    /// (`/posts/{post_id}/comments`): Rails' `shallow: true`.
    pub fn shallow(&mut self) -> &mut Self {
        self.shallow = true;
        self
    }

    /// Extra routes on one record: `/posts/{id}/publish`, named
    /// `publish_post`.
    ///
    /// ```rust
    /// # use loco_rs::prelude::*;
    /// # async fn publish() -> &'static str { "" }
    /// # let mut posts = Resources::plural("posts");
    /// posts.member(|m| {
    ///     m.post("publish", publish);
    /// });
    /// ```
    pub fn member<F>(&mut self, draw: F) -> &mut Self
    where
        F: FnOnce(&mut Extras),
    {
        let mut extras = Extras::default();
        draw(&mut extras);
        self.members.extend(extras.routes);
        self
    }

    /// Extra routes on the whole collection: `/posts/search`, named
    /// `search_posts`.
    pub fn collection<F>(&mut self, draw: F) -> &mut Self
    where
        F: FnOnce(&mut Extras),
    {
        let mut extras = Extras::default();
        draw(&mut extras);
        self.collections.extend(extras.routes);
        self
    }

    /// Draws `child` under this resource's member:
    /// `/posts/{post_id}/comments`.
    pub fn nest(&mut self, child: impl IntoResources) -> &mut Self {
        self.nested.push(child.into_resources());
        self
    }

    /// Applies a reusable set of routes: Rails' `concern`. The concern is a
    /// plain function over the resource.
    ///
    /// ```rust
    /// # use loco_rs::prelude::*;
    /// # async fn like() -> &'static str { "" }
    /// fn likeable(r: &mut Resources) {
    ///     r.member(|m| { m.post("like", like); });
    /// }
    /// # let mut posts = Resources::plural("posts");
    /// posts.with(likeable);
    /// ```
    pub fn with<F>(&mut self, concern: F) -> &mut Self
    where
        F: FnOnce(&mut Self),
    {
        concern(self);
        self
    }

    /// Requires the parameter `param` of this resource's routes to match
    /// `regex` in full: Rails' `constraints: { id: /\d+/ }`. Routes without
    /// that parameter are left alone; a name that is in none of them stops
    /// the boot.
    pub fn constraint(
        &mut self,
        param: impl Into<Cow<'static, str>>,
        regex: impl Into<Cow<'static, str>>,
    ) -> &mut Self {
        self.param_constraints.push((param.into(), regex.into()));
        self
    }

    /// Requires every request to this resource to be for the subdomain `name`: Rails'
    /// `constraints subdomain: "admin"`. It is all of the host but its last
    /// two labels: `a.b` in `a.b.example.com`, and `""` in `example.com`. For
    /// a domain such as `example.co.uk`, use
    /// [`subdomain`](crate::controller::routing::subdomain) in a `constraint_fn`.
    pub fn subdomain(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        self.request_constraints.push(Constraint::subdomain(name));
        self
    }

    /// Requires every request to this resource to pass `check`.
    pub fn constraint_fn<F>(&mut self, check: F) -> &mut Self
    where
        F: Fn(&Parts) -> bool + Send + Sync + 'static,
    {
        self.request_constraints
            .push(Constraint::Request(Arc::new(check)));
        self
    }

    /// Default parameters for every route of this resource.
    pub fn defaults<I>(&mut self, defaults: I) -> &mut Self
    where
        I: IntoIterator<Item = (&'static str, &'static str)>,
    {
        self.defaults.extend(defaults);
        self
    }

    /// Wraps every route of this resource, nested ones included, in `layer`.
    pub fn layer<L>(&mut self, layer: L) -> &mut Self
    where
        L: tower::Layer<axum::routing::Route> + Clone + Send + Sync + 'static,
        L::Service: tower::Service<axum::extract::Request> + Clone + Send + Sync + 'static,
        <L::Service as tower::Service<axum::extract::Request>>::Response:
            axum::response::IntoResponse + 'static,
        <L::Service as tower::Service<axum::extract::Request>>::Error:
            Into<std::convert::Infallible> + 'static,
        <L::Service as tower::Service<axum::extract::Request>>::Future: Send + 'static,
    {
        self.layers.push(LayerFn::new(layer));
        self
    }
}

/// What [`RouteSet::resources`] and [`Resources::nest`] take: a
/// [`Resources`], or a `&mut Resources` as the builder methods return.
pub trait IntoResources {
    /// The resources.
    fn into_resources(self) -> Resources;
}

impl IntoResources for Resources {
    fn into_resources(self) -> Resources {
        self
    }
}

impl IntoResources for &mut Resources {
    fn into_resources(self) -> Resources {
        std::mem::take(self)
    }
}

/// Where a resource is drawn: the path and name prefix its parent gives it.
#[derive(Clone, Default)]
struct Nest {
    /// `/posts/{post_id}`, empty at the top.
    path: String,
    /// `post_`, empty at the top.
    name: String,
    /// A parent asked for shallow members.
    shallow: bool,
}

/// Draws `resources` into `set`.
pub fn draw(set: &mut RouteSet, resources: Resources) {
    draw_in(set, resources, &Nest::default());
}

fn draw_in(set: &mut RouteSet, mut res: Resources, nest: &Nest) {
    let layers = std::mem::take(&mut res.layers);
    let request_constraints = std::mem::take(&mut res.request_constraints);
    let defaults = std::mem::take(&mut res.defaults);
    set.scope("/", |set| {
        for layer in layers {
            set.push_scope_layer(layer);
        }
        for constraint in request_constraints {
            set.push_scope_constraint(constraint);
        }
        set.defaults(defaults);
        draw_routes(set, res, nest);
    });
}

fn draw_routes(set: &mut RouteSet, mut res: Resources, nest: &Nest) {
    let param = res.param.unwrap_or("id");
    let plural = res.name.clone();
    let singular = singular_of(&res);
    let segment = res
        .path
        .as_deref()
        .unwrap_or(&plural)
        .trim_matches('/')
        .to_string();

    let collection = format!("{}/{segment}", nest.path);
    let is_shallow = nest.shallow && !nest.path.is_empty();
    let member_collection = if is_shallow {
        format!("/{segment}")
    } else {
        collection.clone()
    };
    let member = if res.singular {
        member_collection
    } else {
        format!("{member_collection}/{{{param}}}")
    };
    let collection_prefix = nest.name.clone();
    let member_prefix = if is_shallow {
        String::new()
    } else {
        nest.name.clone()
    };

    let mut taken: HashSet<String> = HashSet::new();
    // The key may be constrained on a resource drawn without members. Any
    // other name no route has is a mistake: it goes to the last route, for
    // the check at boot to refuse.
    let mut unused: Vec<_> = res.param_constraints.clone();
    unused.retain(|(field, _)| field != param);
    let mut placed = false;
    let mut place = |set: &mut RouteSet,
                     mut route: Route,
                     path: &str,
                     name: Option<String>,
                     res: &Resources| {
        route.set_path(Pattern::parse(path));
        let name = name.filter(|n| taken.insert(n.clone()));
        let route = set.push(route);
        if let Some(name) = name {
            route.name(name);
        }
        route.param(param);
        for (field, regex) in &res.param_constraints {
            if Pattern::parse(path).has_param(field) {
                route.constraint(field.clone(), regex.clone());
                unused.retain(|(name, _)| name != field);
            }
        }
        placed = true;
    };

    // Rails draws what the block says first, then the standard actions.
    let plural_name = |prefix: &str| format!("{prefix}{plural}");
    let singular_name = |prefix: &str| format!("{prefix}{singular}");

    for route in std::mem::take(&mut res.collections) {
        let (path, name) = extra(&route, &collection, |seg| {
            format!("{seg}_{}", plural_name(&collection_prefix))
        });
        place(set, route, &path, Some(name), &res);
    }
    for route in std::mem::take(&mut res.members) {
        let (path, name) = extra(&route, &member, |seg| {
            format!("{seg}_{}", singular_name(&member_prefix))
        });
        place(set, route, &path, Some(name), &res);
    }

    let child_nest = Nest {
        path: if res.singular {
            member.clone()
        } else {
            member.replace(&format!("{{{param}}}"), &format!("{{{singular}_{param}}}"))
        },
        name: format!("{member_prefix}{singular}_"),
        shallow: nest.shallow || res.shallow,
    };
    for child in std::mem::take(&mut res.nested) {
        draw_in(set, child, &child_nest);
    }

    let mut actions = std::mem::take(&mut res.actions);
    actions.sort_by_key(|(action, _)| *action);
    for (action, route) in actions {
        let (path, name) = match action {
            Action::Create if res.singular => (member.clone(), singular_name(&member_prefix)),
            Action::Index | Action::Create => (collection.clone(), plural_name(&collection_prefix)),
            Action::New => (
                format!("{collection}/{}", res.path_names.new),
                format!("new_{}", singular_name(&collection_prefix)),
            ),
            Action::Edit => (
                format!("{member}/{}", res.path_names.edit),
                format!("edit_{}", singular_name(&member_prefix)),
            ),
            Action::Show | Action::Update | Action::Destroy => {
                (member.clone(), singular_name(&member_prefix))
            }
        };
        place(set, route, &path, Some(name), &res);
    }
    if placed {
        constrain_last(set, unused);
    }
}

/// The name of one of them.
fn singular_of(res: &Resources) -> String {
    if res.singular {
        res.name.clone()
    } else {
        singularize(&res.name)
    }
}

/// `cruet::to_singular`, without the 27 regexes it compiles the first time it is
/// called: more work than everything else a small app does before it answers.
fn singularize(name: &str) -> String {
    singularize_ascii(name).unwrap_or_else(|| cruet::to_singular(name))
}

/// The singular by the rules of `cruet`, which only look at the end of the last
/// word. `None` when that has more than ASCII letters and digits in it.
fn singularize_ascii(name: &str) -> Option<String> {
    let start = name.rfind(['-', '_']).map_or(0, |at| at + 1);
    let (prefix, word) = name.split_at(start);
    word.bytes()
        .all(|b| b.is_ascii_alphanumeric())
        .then(|| match singular_word(word) {
            Some((stem, ending)) => format!("{prefix}{stem}{ending}"),
            None => name.to_string(),
        })
}

/// What is left of `word` and the ending it gets, or `None` when it stays as it is.
fn singular_word(word: &str) -> Option<(&str, &'static str)> {
    /// `(ends of what is left, endings taken off, ending put on)`; the first that matches counts.
    type Rule = (
        &'static [&'static str],
        &'static [&'static str],
        &'static str,
    );
    const AT_FIRST: &[Rule] = &[
        (&["database"], &["s"], ""),
        (&["quiz"], &["zes"], ""),
        (&["matr"], &["ices"], "ix"),
        (&["vert", "ind"], &["ices"], "ex"),
    ];
    const AFTER_OX: &[Rule] = &[
        (&["alias", "status"], &["es", ""], ""),
        (&["octop", "vir"], &["us", "i"], "us"),
    ];
    const AFTER_AXIS: &[Rule] = &[
        (&["cris", "test"], &["is", "es"], "is"),
        (&["shoe"], &["s"], ""),
        (&["bus"], &["es", ""], ""),
        (&["m", "l"], &["ice"], "ouse"),
        (&["x", "ch", "ss", "sh"], &["es"], ""),
        (&["m"], &["ovies"], "ovie"),
        (&["s"], &["eries"], "eries"),
    ];
    const AFTER_Y: &[Rule] = &[
        (&["l", "r"], &["ves"], "f"),
        (&["tive", "hive"], &["s"], ""),
    ];
    const LAST: &[Rule] = &[
        (
            &[
                "analy", "ba", "diagno", "parenthe", "progno", "synop", "the",
            ],
            &["sis", "ses"],
            "sis",
        ),
        (&["t", "i"], &["a"], "um"),
        (&["o"], &["es"], ""),
        (&["n"], &["ews"], "ews"),
        (&["ss"], &[""], ""),
        (&[""], &["s"], ""),
    ];
    const IRREGULAR: &[(&str, &str)] = &[
        ("oxen", "ox"),
        ("boxes", "box"),
        ("men", "man"),
        ("women", "woman"),
        ("dice", "die"),
        ("yeses", "yes"),
        ("feet", "foot"),
        ("eaves", "eave"),
        ("geese", "goose"),
        ("teeth", "tooth"),
        ("quizzes", "quiz"),
    ];
    /// Words without a plural that a rule would change.
    const UNCOUNTABLE: &[&str] = &[
        "athletics",
        "chaos",
        "chess",
        "crossroads",
        "economics",
        "ethics",
        "gallows",
        "genetics",
        "gymnastics",
        "happiness",
        "linguistics",
        "loneliness",
        "mathematics",
        "measles",
        "mumps",
        "news",
        "pasta",
        "physics",
        "series",
        "species",
        "tennis",
    ];
    if UNCOUNTABLE.contains(&word) {
        return None;
    }
    let first_of = |rules: &[Rule]| {
        rules.iter().find_map(|(ends, endings, ending)| {
            endings
                .iter()
                .filter_map(|taken| word.strip_suffix(taken))
                .find(|stem| ends.iter().any(|end| stem.ends_with(end)))
                .map(|stem| (stem, *ending))
        })
    };
    if let Some((_, singular)) = IRREGULAR.iter().find(|(plural, _)| *plural == word) {
        return Some(("", singular));
    }
    first_of(AT_FIRST)
        .or_else(|| word.starts_with("oxen").then_some(("ox", "")))
        .or_else(|| first_of(AFTER_OX))
        .or_else(|| ["axis", "axes"].contains(&word).then_some(("a", "xis")))
        .or_else(|| first_of(AFTER_AXIS))
        .or_else(|| {
            let stem = word.strip_suffix("ies")?;
            let vowel = stem.is_empty() || stem.ends_with(['a', 'e', 'i', 'o', 'u', 'y']);
            (!vowel || stem.ends_with("qu")).then_some((stem, "y"))
        })
        .or_else(|| first_of(AFTER_Y))
        .or_else(|| {
            let stem = word.strip_suffix("ves")?;
            (!stem.is_empty() && !stem.ends_with('f')).then_some((stem, "fe"))
        })
        .or_else(|| first_of(LAST))
}

fn constrain_last(set: &mut RouteSet, constraints: Vec<(Cow<'static, str>, Cow<'static, str>)>) {
    if let Some(route) = set.last_mut() {
        for (field, regex) in constraints {
            route.constraint(field, regex);
        }
    }
}

/// The path and default name of an extra route under `base`; the name is
/// built from the route's static segments by `with_segments`, unless the
/// route was named.
fn extra(route: &Route, base: &str, with_segments: impl Fn(&str) -> String) -> (String, String) {
    let relative = route.path();
    let path = format!("{base}{}", relative.as_str().trim_end_matches('/'));
    let segments: Vec<String> = relative
        .segments()
        .iter()
        .filter_map(|s| match s {
            super::pattern::Segment::Static(s) => Some(s.replace('-', "_")),
            _ => None,
        })
        .collect();
    let name = route
        .route_name()
        .map_or_else(|| with_segments(&segments.join("_")), str::to_string);
    (path, name)
}

/// The resources of a controller module: Rails' `resources :posts`.
///
/// `resources!(posts)` lists the seven standard actions from the module
/// `posts` (`posts::index`, `posts::show`, ..); `only:` and `except:` choose
/// among them, and a module path (`api::posts`) works too. An action the
/// module lacks is a compile error, not a runtime one.
///
/// ```rust
/// use loco_rs::prelude::*;
/// # mod posts {
/// #     pub async fn index() -> &'static str { "" }
/// #     pub async fn show() -> &'static str { "" }
/// #     pub async fn new() -> &'static str { "" }
/// #     pub async fn create() -> &'static str { "" }
/// #     pub async fn edit() -> &'static str { "" }
/// #     pub async fn update() -> &'static str { "" }
/// #     pub async fn destroy() -> &'static str { "" }
/// # }
/// let all = resources!(posts);
/// let some = resources!(posts, only: [index, show]);
/// let fewer = resources!(posts, except: [new, edit]);
/// ```
///
/// The result is a [`Resources`](crate::controller::Resources) to chain
/// (`.param("slug")`, `.nest(..)`) and draw with
/// [`RouteSet::resources`](crate::controller::RouteSet::resources).
#[macro_export]
macro_rules! resources {
    ($($seg:ident)::+ $(,)?) => {
        $crate::__resource_set!({ plural [$($seg)::+] } [1 1 1 1 1 1 1] 1)
    };
    ($($seg:ident)::+, only: [$($only:ident),* $(,)?] $(,)?) => {
        $crate::__resource_set!({ plural [$($seg)::+] } [0 0 0 0 0 0 0] 1 $($only)*)
    };
    ($($seg:ident)::+, except: [$($except:ident),* $(,)?] $(,)?) => {
        $crate::__resource_set!({ plural [$($seg)::+] } [1 1 1 1 1 1 1] 0 $($except)*)
    };
}

/// The singular resource of a controller module: Rails' `resource :profile`.
///
/// One per user or per parent, so no `{id}` in its paths and no
/// `index`; the actions are `new`, `create`, `show`, `edit`, `update` and
/// `destroy`, chosen with `only:` and `except:` as in
/// [`resources!`](crate::resources).
///
/// ```rust
/// use loco_rs::prelude::*;
/// # mod profile {
/// #     pub async fn show() -> &'static str { "" }
/// #     pub async fn update() -> &'static str { "" }
/// # }
/// let mut routes = RouteSet::new();
/// routes.resource(resource!(profile, only: [show, update]));
/// assert_eq!(routes.entries()[0].path().as_str(), "/profile");
/// ```
#[macro_export]
macro_rules! resource {
    ($($seg:ident)::+ $(,)?) => {
        $crate::__resource_set!({ singular [$($seg)::+] } [0 1 1 1 1 1 1] 1)
    };
    ($($seg:ident)::+, only: [$($only:ident),* $(,)?] $(,)?) => {
        $crate::__resource_set!({ singular [$($seg)::+] } [0 0 0 0 0 0 0] 1 $($only)*)
    };
    ($($seg:ident)::+, except: [$($except:ident),* $(,)?] $(,)?) => {
        $crate::__resource_set!({ singular [$($seg)::+] } [0 1 1 1 1 1 1] 0 $($except)*)
    };
}

/// Sets the flag of each listed action to `$v`, then builds the resource.
#[doc(hidden)]
#[macro_export]
macro_rules! __resource_set {
    ($ctx:tt [$($f:tt)*] $v:tt) => {
        $crate::__resource_build!($ctx $($f)*)
    };
    ($ctx:tt [$_a:tt $b:tt $c:tt $d:tt $e:tt $f:tt $g:tt] $v:tt index $($rest:ident)*) => {
        $crate::__resource_set!($ctx [$v $b $c $d $e $f $g] $v $($rest)*)
    };
    ($ctx:tt [$a:tt $_b:tt $c:tt $d:tt $e:tt $f:tt $g:tt] $v:tt create $($rest:ident)*) => {
        $crate::__resource_set!($ctx [$a $v $c $d $e $f $g] $v $($rest)*)
    };
    ($ctx:tt [$a:tt $b:tt $_c:tt $d:tt $e:tt $f:tt $g:tt] $v:tt new $($rest:ident)*) => {
        $crate::__resource_set!($ctx [$a $b $v $d $e $f $g] $v $($rest)*)
    };
    ($ctx:tt [$a:tt $b:tt $c:tt $_d:tt $e:tt $f:tt $g:tt] $v:tt edit $($rest:ident)*) => {
        $crate::__resource_set!($ctx [$a $b $c $v $e $f $g] $v $($rest)*)
    };
    ($ctx:tt [$a:tt $b:tt $c:tt $d:tt $_e:tt $f:tt $g:tt] $v:tt show $($rest:ident)*) => {
        $crate::__resource_set!($ctx [$a $b $c $d $v $f $g] $v $($rest)*)
    };
    ($ctx:tt [$a:tt $b:tt $c:tt $d:tt $e:tt $_f:tt $g:tt] $v:tt update $($rest:ident)*) => {
        $crate::__resource_set!($ctx [$a $b $c $d $e $v $g] $v $($rest)*)
    };
    ($ctx:tt [$a:tt $b:tt $c:tt $d:tt $e:tt $f:tt $_g:tt] $v:tt destroy $($rest:ident)*) => {
        $crate::__resource_set!($ctx [$a $b $c $d $e $f $v] $v $($rest)*)
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __resource_build {
    ({ $kind:ident [$($seg:ident)::+] } $a:tt $b:tt $c:tt $d:tt $e:tt $f:tt $g:tt) => {{
        let mut resources = $crate::controller::Resources::$kind(stringify!($($seg)::+));
        $crate::__resource_action!(resources [$($seg)::+] $a index);
        $crate::__resource_action!(resources [$($seg)::+] $b create);
        $crate::__resource_action!(resources [$($seg)::+] $c new);
        $crate::__resource_action!(resources [$($seg)::+] $d edit);
        $crate::__resource_action!(resources [$($seg)::+] $e show);
        $crate::__resource_action!(resources [$($seg)::+] $f update);
        $crate::__resource_action!(resources [$($seg)::+] $g destroy);
        resources
    }};
}

#[doc(hidden)]
#[macro_export]
macro_rules! __resource_action {
    ($r:ident [$($seg:ident)::+] 1 $action:ident) => {
        $r.$action($($seg::)+$action);
    };
    ($r:ident [$($seg:ident)::+] 0 $action:ident) => {};
}

#[cfg(test)]
mod tests {
    use axum::http::Method;
    use tower::ServiceExt;

    use super::{singularize, singularize_ascii};
    use crate::controller::{RouteSet, Verbs};

    macro_rules! controller {
        ($($action:ident),*) => {
            $(#[allow(dead_code)] pub async fn $action() -> &'static str { stringify!($action) })*
        };
    }
    mod controllers {
        pub mod posts {
            controller!(index, create, new, edit, show, update, destroy, publish, search);
        }
        pub mod comments {
            controller!(index, create, new, edit, show, update, destroy, like);
        }
        pub mod likes {
            controller!(index, create);
        }
        pub mod profile {
            controller!(create, new, edit, show, update, destroy);
        }
        pub mod api {
            pub mod posts {
                controller!(index, show, create, update, destroy);
            }
        }
    }
    use controllers::{api, comments, likes, posts, profile};

    fn rows(routes: &RouteSet) -> Vec<String> {
        routes
            .entries()
            .iter()
            .map(|r| {
                format!(
                    "{} {} {} {}",
                    r.route_name().unwrap_or("-"),
                    r.verbs(),
                    r.path(),
                    r.to_action()
                )
            })
            .collect()
    }

    #[test]
    fn standard_actions_have_rails_paths_verbs_and_names() {
        let mut routes = RouteSet::new();
        routes.resources(resources!(posts));
        assert_eq!(
            rows(&routes),
            vec![
                "posts GET /posts posts#index",
                "- POST /posts posts#create",
                "new_post GET /posts/new posts#new",
                "edit_post GET /posts/{id}/edit posts#edit",
                "post GET /posts/{id} posts#show",
                "- PUT|PATCH /posts/{id} posts#update",
                "- DELETE /posts/{id} posts#destroy",
            ]
        );
    }

    #[test]
    fn only_and_except_choose_actions() {
        let mut routes = RouteSet::new();
        routes.resources(resources!(posts, only: [show, index]));
        assert_eq!(
            rows(&routes),
            vec![
                "posts GET /posts posts#index",
                "post GET /posts/{id} posts#show"
            ]
        );

        let mut routes = RouteSet::new();
        routes.resources(resources!(posts, except: [new, edit, destroy, update]));
        let actions: Vec<_> = routes.iter().map(|r| r.action()).collect();
        assert_eq!(actions, vec!["index", "create", "show"]);
    }

    #[test]
    fn the_first_route_to_a_name_keeps_it() {
        let mut routes = RouteSet::new();
        routes.resources(resources!(posts, only: [create, update, destroy]));
        assert_eq!(
            rows(&routes),
            vec![
                "posts POST /posts posts#create",
                "post PUT|PATCH /posts/{id} posts#update",
                "- DELETE /posts/{id} posts#destroy",
            ]
        );
    }

    #[test]
    fn a_namespace_prefixes_names_and_controllers() {
        let mut routes = RouteSet::new();
        routes.namespace("api", |api| {
            api.resources(resources!(api::posts, except: [new, edit]));
        });
        let rows = rows(&routes);
        assert_eq!(rows[0], "api_posts GET /api/posts api/posts#index");
        assert_eq!(rows[2], "api_post GET /api/posts/{id} api/posts#show");
    }

    #[test]
    fn singular_resources_have_no_id_and_no_index() {
        let mut routes = RouteSet::new();
        routes.resource(resource!(profile));
        assert_eq!(
            rows(&routes),
            vec![
                "profile POST /profile profile#create",
                "new_profile GET /profile/new profile#new",
                "edit_profile GET /profile/edit profile#edit",
                "- GET /profile profile#show",
                "- PUT|PATCH /profile profile#update",
                "- DELETE /profile profile#destroy",
            ]
        );
    }

    #[test]
    fn param_path_name_and_path_names() {
        let mut routes = RouteSet::new();
        routes.resources(
            resources!(posts, only: [new, edit, show])
                .param("slug")
                .path("articles")
                .name("articles")
                .path_names(super::PathNames {
                    new: "nuevo",
                    edit: "editar",
                }),
        );
        assert_eq!(
            rows(&routes),
            vec![
                "new_article GET /articles/nuevo posts#new",
                "edit_article GET /articles/{slug}/editar posts#edit",
                "article GET /articles/{slug} posts#show",
            ]
        );
        assert!(routes.iter().all(|r| r.param_name() == "slug"));
    }

    #[test]
    fn member_and_collection_routes() {
        let mut routes = RouteSet::new();
        routes.resources(
            resources!(posts, only: [show])
                .member(|m| {
                    m.post("publish", posts::publish);
                })
                .collection(|c| {
                    c.get("/search", posts::search);
                    c.get("archived/recent", posts::search)
                        .name("recent_archive");
                }),
        );
        assert_eq!(
            rows(&routes),
            vec![
                "search_posts GET /posts/search posts#search",
                "recent_archive GET /posts/archived/recent posts#search",
                "publish_post POST /posts/{id}/publish posts#publish",
                "post GET /posts/{id} posts#show",
            ]
        );
    }

    #[test]
    fn nesting_renames_the_parent_param() {
        let mut routes = RouteSet::new();
        routes.resources(
            resources!(posts, only: [show]).nest(
                resources!(comments, only: [index, new, show])
                    .nest(resources!(likes, only: [index]))
                    .member(|m| {
                        m.post("like", comments::like);
                    }),
            ),
        );
        assert_eq!(
            rows(&routes),
            vec![
                "like_post_comment POST /posts/{post_id}/comments/{id}/like comments#like",
                "post_comment_likes GET /posts/{post_id}/comments/{comment_id}/likes likes#index",
                "post_comments GET /posts/{post_id}/comments comments#index",
                "new_post_comment GET /posts/{post_id}/comments/new comments#new",
                "post_comment GET /posts/{post_id}/comments/{id} comments#show",
                "post GET /posts/{id} posts#show",
            ]
        );
        assert!(routes.check().errors().is_empty(), "{:?}", routes.check());
    }

    #[test]
    fn a_custom_param_is_prefixed_when_nested() {
        let mut routes = RouteSet::new();
        routes.resources(
            resources!(posts, only: [show])
                .param("slug")
                .nest(resources!(comments, only: [index])),
        );
        assert_eq!(
            routes.entries()[0].path().as_str(),
            "/posts/{post_slug}/comments"
        );
        assert_eq!(routes.entries()[1].path().as_str(), "/posts/{slug}");
    }

    #[test]
    fn shallow_nesting_keeps_members_at_the_top() {
        let mut routes = RouteSet::new();
        routes.resources(
            resources!(posts, only: [index])
                .shallow()
                .nest(resources!(comments, only: [index, create, edit, show, destroy])),
        );
        assert_eq!(
            rows(&routes),
            vec![
                "post_comments GET /posts/{post_id}/comments comments#index",
                "- POST /posts/{post_id}/comments comments#create",
                "edit_comment GET /comments/{id}/edit comments#edit",
                "comment GET /comments/{id} comments#show",
                "- DELETE /comments/{id} comments#destroy",
                "posts GET /posts posts#index",
            ]
        );
    }

    #[test]
    fn concerns_are_plain_functions() {
        fn likeable(r: &mut super::Resources) {
            r.member(|m| {
                m.post("like", comments::like);
            });
        }
        let mut routes = RouteSet::new();
        routes.resources(resources!(posts, only: [show]).with(likeable));
        routes.resources(resources!(comments, only: [show]).with(likeable));
        let names: Vec<_> = routes.iter().filter_map(|r| r.route_name()).collect();
        assert_eq!(names, vec!["like_post", "post", "like_comment", "comment"]);
    }

    #[test]
    fn constraints_apply_where_the_param_is() {
        let mut routes = RouteSet::new();
        routes.resources(resources!(posts, only: [index, show]).constraint("id", r"\d+"));
        assert!(routes.entries()[0].constraints().is_empty());
        assert_eq!(routes.entries()[1].constraints().len(), 1);
        assert!(routes.check().warnings().is_empty(), "{:?}", routes.check());
    }

    #[test]
    fn layers_defaults_and_request_constraints_cover_the_whole_resource() {
        let mut routes = RouteSet::new();
        routes.resources(
            resources!(posts, only: [index])
                .layer(tower_http::timeout::TimeoutLayer::with_status_code(
                    axum::http::StatusCode::REQUEST_TIMEOUT,
                    std::time::Duration::from_secs(5),
                ))
                .defaults([("format", "json")])
                .constraint_fn(|parts| parts.method == Method::GET)
                .nest(resources!(comments, only: [index])),
        );
        for route in routes.iter() {
            assert_eq!(route.layers().len(), 1, "{route:?}");
            assert_eq!(route.default_params(), &[("format", "json")]);
            assert_eq!(route.constraints().len(), 1);
        }
    }

    #[test]
    fn a_resource_taken_by_reference_draws_once() {
        let mut posts = resources!(posts, only: [index]);
        posts.param("slug");
        let mut routes = RouteSet::new();
        routes.resources(&mut posts);
        assert_eq!(routes.len(), 1);
        routes.resources(&mut posts);
        assert_eq!(routes.len(), 1, "the first draw took it");
    }

    #[test]
    fn routes_know_where_the_resource_was_drawn() {
        let mut routes = RouteSet::new();
        routes.resources(resources!(posts, only: [index]));
        assert!(routes.entries()[0]
            .source()
            .file()
            .ends_with("resources.rs"));
        assert_eq!(routes.entries()[0].verbs(), Verbs::GET);
    }

    #[tokio::test]
    async fn resources_serve_requests() {
        let mut routes = RouteSet::new();
        routes.resources(
            resources!(posts, only: [index, show, update])
                .constraint("id", r"\d+")
                .member(|m| {
                    m.post("publish", posts::publish);
                }),
        );
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let app = routes.into_router(&ctx).expect("compiles").with_state(ctx);
        for (method, uri, status) in [
            (Method::GET, "/posts", 200),
            (Method::GET, "/posts/7", 200),
            (Method::PATCH, "/posts/7", 200),
            (Method::PUT, "/posts/7", 200),
            (Method::POST, "/posts/7/publish", 200),
            (Method::GET, "/posts/seven", 404),
            (Method::DELETE, "/posts/7", 405),
        ] {
            let res = app
                .clone()
                .oneshot(
                    axum::http::Request::builder()
                        .method(method.clone())
                        .uri(uri)
                        .body(axum::body::Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(res.status(), status, "{method} {uri}");
        }
    }

    #[test]
    fn plural_and_singular_names() {
        for (plural, singular) in [
            ("posts", "post"),
            ("categories", "category"),
            ("addresses", "address"),
        ] {
            assert_eq!(singularize(plural), singular);
        }
    }

    /// Every ending a rule of `cruet` names, after every beginning that could decide between two.
    #[test]
    fn singular_names_are_the_ones_cruet_gives() {
        let endings = [
            "", "s", "ss", "ews", "es", "a", "sis", "ses", "ves", "ies", "eries", "ovies", "ice",
            "is", "xis", "xes", "us", "i", "en", "ices", "zes", "e", "y", "men", "z",
        ];
        let stems = [
            "", "n", "o", "t", "i", "f", "x", "ch", "ss", "sh", "m", "l", "r", "s", "a", "e", "u",
            "y", "qu", "q", "b", "analy", "ba", "diagno", "parenthe", "progno", "synop", "the",
            "hive", "tive", "bus", "shoe", "cris", "test", "octop", "vir", "alias", "status", "ox",
            "oxen", "vert", "ind", "matr", "quiz", "database", "box", "wom", "di", "yes", "fe",
            "eav", "gee", "tee", "item2", "Post", "BUS",
        ];
        let words = stems
            .iter()
            .flat_map(|stem| endings.iter().map(move |ending| format!("{stem}{ending}")))
            .chain(
                [
                    "men",
                    "women",
                    "dice",
                    "feet",
                    "geese",
                    "teeth",
                    "quizzes",
                    "eaves",
                    "yeses",
                    "posts",
                    "people",
                    "news",
                    "caf\u{e9}s",
                    "a.posts",
                    "posts/",
                    "oxenfoo",
                    "advice",
                    "athletics",
                    "chaos",
                    "chess",
                    "crossroads",
                    "economics",
                    "ethics",
                    "gallows",
                    "genetics",
                    "gymnastics",
                    "happiness",
                    "ice",
                    "lava",
                    "linguini",
                    "linguistics",
                    "loneliness",
                    "macaroni",
                    "mathematics",
                    "measles",
                    "mumps",
                    "pasta",
                    "physics",
                    "rice",
                    "series",
                    "spaghetti",
                    "species",
                    "tennis",
                    "yoga",
                    "aircraft",
                ]
                .map(String::from),
            );
        for word in words {
            for name in [
                word.clone(),
                format!("x{word}"),
                format!("line_{word}"),
                format!("line-{word}"),
            ] {
                assert_eq!(singularize(&name), cruet::to_singular(&name), "{name}");
            }
        }
    }

    /// Compiling them is most of the time a small app takes to start.
    #[test]
    fn naming_a_route_compiles_no_regex() {
        for name in ["posts", "line_items", "people", "api_v2_keys", "Posts", ""] {
            assert!(singularize_ascii(name).is_some(), "{name}");
        }
    }
}
