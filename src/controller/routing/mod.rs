//! The app's routes as data: [`RouteSet`] is drawn in `Hooks::routes`, each
//! [`Route`] knows its verbs, [`Pattern`], name, controller and action, and
//! what it runs ([`Endpoint`]).

mod args;
mod compile;
mod fallthrough;
mod host;
mod overlap;
pub(crate) mod params;
mod pattern;
mod report;
mod resources;
mod route;
mod set;
mod table;
mod verbs;

pub use compile::RouteCheck;
pub use host::subdomain;
pub use params::{path, PathArgs, PathParams};
pub use pattern::{Pattern, Segment};
pub use report::{RouteFilter, RouteReport, RouteRow};
pub use resources::{Extras, IntoResources, PathNames, Resources};
pub use route::{
    Constraint, Endpoint, HandlerTarget, LayerFn, MountTarget, RedirectTarget, Route, RouteHandler,
};
pub use set::RouteSet;
#[cfg(feature = "embedded-assets")]
pub(crate) use table::decode;
pub use table::{Recognized, RouteTable};
pub use verbs::Verbs;

#[cfg(test)]
mod tests {
    use axum::{http::Method, Router};
    use tower_http::timeout::TimeoutLayer;

    use super::*;

    mod controllers {
        pub mod posts {
            pub async fn index() -> &'static str {
                "index"
            }
            pub async fn show() -> &'static str {
                "show"
            }
            pub async fn show_v2() -> &'static str {
                "show v2"
            }
        }
        pub mod api {
            pub mod posts {
                pub async fn show() -> &'static str {
                    "api show"
                }
            }
        }
    }
    use controllers::{api, posts};

    fn timeout() -> TimeoutLayer {
        TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            std::time::Duration::from_secs(5),
        )
    }

    #[test]
    fn draws_verbs_with_identity() {
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index).name("posts");
        routes.post("posts/", posts::index);
        routes.on([Method::PUT, Method::PATCH], "/posts/{id}", posts::show);
        routes.any("/anything", posts::show);

        let r = &routes.entries()[0];
        assert_eq!(r.verbs(), Verbs::GET);
        assert_eq!(r.path().as_str(), "/posts");
        assert_eq!(r.route_name(), Some("posts"));
        assert!(r.handler_id().is_some());
        assert_eq!(r.controller(), "posts");
        assert_eq!(r.action(), "index");
        assert_eq!(r.param_name(), "id");
        assert_eq!(r.to_action(), "posts#index");
        assert!(r.source().file().ends_with("routing/mod.rs"));

        assert_eq!(routes.entries()[1].path().as_str(), "/posts");
        assert_eq!(routes.entries()[2].verbs(), Verbs::PUT | Verbs::PATCH);
        assert!(routes.entries()[3].verbs().is_any());
        assert_ne!(
            routes.entries()[0].handler_id(),
            routes.entries()[2].handler_id()
        );
    }

    #[test]
    fn root_is_named_and_follows_its_namespace() {
        let mut routes = RouteSet::new();
        routes.root(posts::index);
        routes.namespace("admin", |admin| {
            admin.root(posts::index);
        });
        let routes = routes.into_routes();
        assert_eq!(routes[0].path().as_str(), "/");
        assert_eq!(routes[0].route_name(), Some("root"));
        assert_eq!(routes[1].path().as_str(), "/admin");
        assert_eq!(routes[1].route_name(), Some("admin_root"));
    }

    #[test]
    fn namespace_sets_path_and_name_scope_only_path() {
        let mut routes = RouteSet::new();
        routes.namespace("api", |api| {
            api.get("/posts/{id}", api::posts::show).name("post");
            api.namespace("v1", |v1| {
                v1.get("/posts/{id}", api::posts::show).name("post");
            });
            api.scope("/legacy", |s| {
                s.get("/posts", posts::index).name("legacy_posts");
            });
        });
        let routes = routes.into_routes();
        let got: Vec<_> = routes
            .iter()
            .map(|r| (r.path().as_str(), r.route_name().unwrap(), r.to_action()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("/api/posts/{id}", "api_post", "api/posts#show".to_string()),
                (
                    "/api/v1/posts/{id}",
                    "api_v1_post",
                    "api/posts#show".to_string()
                ),
                (
                    "/api/legacy/posts",
                    "api_legacy_posts",
                    "posts#index".to_string()
                ),
            ]
        );
    }

    #[test]
    fn scope_attributes_cover_routes_drawn_before_them() {
        let mut routes = RouteSet::new();
        routes.scope("/admin", |admin| {
            admin.get("/stats", posts::index).name("stats");
            admin
                .name_prefix("admin")
                .layer(timeout())
                .defaults([("format", "json")])
                .constraint_fn(|parts| parts.headers.contains_key("x-admin"));
        });
        routes.get("/public", posts::index).name("public");
        let routes = routes.into_routes();
        let admin = &routes[0];
        assert_eq!(admin.route_name(), Some("admin_stats"));
        assert_eq!(admin.layers().len(), 1);
        assert!(admin.layers()[0].name().contains("TimeoutLayer"));
        assert_eq!(admin.default_params(), &[("format", "json")]);
        assert_eq!(admin.constraints().len(), 1);
        let public = &routes[1];
        assert_eq!(public.route_name(), Some("public"));
        assert!(public.layers().is_empty() && public.constraints().is_empty());
    }

    #[test]
    fn scope_layers_wrap_route_layers() {
        #[derive(Clone)]
        struct Outer;
        impl<S> tower::Layer<S> for Outer {
            type Service = S;
            fn layer(&self, inner: S) -> S {
                inner
            }
        }
        let mut routes = RouteSet::new();
        routes.layer(Outer);
        routes.scope("/a", |a| {
            a.layer(timeout());
            a.get("/x", posts::index).layer(Outer);
        });
        let routes = routes.into_routes();
        let names: Vec<_> = routes[0].layers().iter().map(LayerFn::name).collect();
        assert_eq!(names.len(), 3);
        assert!(names[0].ends_with("Outer"));
        assert!(names[1].contains("TimeoutLayer"));
        assert!(names[2].ends_with("Outer"));
    }

    #[cfg(feature = "auth")]
    #[test]
    fn the_mark_of_an_open_route_stays_outside_every_scope() {
        use crate::auth::RequireAuthentication;

        let mut routes = RouteSet::new();
        routes.layer(timeout());
        routes.scope("/", |s| {
            s.layer(RequireAuthentication);
            s.get("/mine", posts::index);
            s.allow_unauthenticated(|open| {
                open.scope("/nested", |n| {
                    n.layer(timeout());
                    n.post("/session", posts::show)
                        .rate_limit(10, std::time::Duration::from_secs(180));
                });
            });
        });
        let routes = routes.into_routes();
        let names = |at: usize| -> Vec<&str> {
            let layers = routes[at].layers().iter();
            layers
                .map(|l| l.name().split('<').next().unwrap())
                .map(|name| name.rsplit("::").next().unwrap())
                .collect()
        };
        assert_eq!(names(0), ["TimeoutLayer", "RequireAuthentication"]);
        assert_eq!(
            names(1),
            [
                "Extension",
                "TimeoutLayer",
                "RequireAuthentication",
                "TimeoutLayer",
                "RateLimit"
            ]
        );
    }

    /// What `generate authentication` writes in `src/routes.rs`.
    #[cfg(all(feature = "auth", loco_db))]
    #[tokio::test]
    async fn sign_in_routes_are_open_limited_and_the_rest_closed() {
        use std::time::Duration;

        use axum::{
            body::Body,
            http::{Request, StatusCode},
        };
        use tower::ServiceExt;

        use crate::{auth::RequireAuthentication, controller::scope_requests, resource, resources};

        pub mod sessions {
            pub async fn new() -> &'static str {
                "form"
            }
            pub async fn create() -> &'static str {
                "in"
            }
            pub async fn destroy() -> &'static str {
                "out"
            }
        }
        pub mod passwords {
            use axum::extract::Path;
            pub async fn update(Path(token): Path<String>) -> String {
                token
            }
        }

        let mut routes = RouteSet::new();
        routes.layer(RequireAuthentication);
        routes.allow_unauthenticated(|routes| {
            routes
                .post("/session", sessions::create)
                .rate_limit(2, Duration::from_secs(180));
            routes.resource(
                resource!(sessions, only: [new, destroy])
                    .name("session")
                    .path("session"),
            );
            routes.resources(resources!(passwords, only: [update]).param("token"));
        });
        routes.get("/posts", posts::index);

        let ctx = crate::tests_cfg::app::get_app_context().await;
        let routes = routes.into_routes();
        let router = compile::compile(&routes, &ctx).unwrap();
        let app = scope_requests(router, &ctx).with_state(ctx);
        for (method, path, want) in [
            ("GET", "/session/new", StatusCode::OK),
            ("DELETE", "/session", StatusCode::OK),
            ("PATCH", "/passwords/abc", StatusCode::OK),
            ("GET", "/posts", StatusCode::UNAUTHORIZED),
            ("POST", "/session", StatusCode::OK),
            ("POST", "/session", StatusCode::OK),
            ("POST", "/session", StatusCode::TOO_MANY_REQUESTS),
            // Only signing in is limited.
            ("DELETE", "/session", StatusCode::OK),
        ] {
            let req = Request::builder().method(method).uri(path);
            let res = app.clone().oneshot(req.body(Body::empty()).unwrap());
            assert_eq!(res.await.unwrap().status(), want, "{method} {path}");
        }
    }

    #[test]
    fn route_options() {
        let mut routes = RouteSet::new();
        routes
            .get("/posts/{slug}", posts::show)
            .name("post")
            .param("slug")
            .constraint("slug", "[a-z-]+")
            .defaults([("format", "json")]);
        let r = &routes.entries()[0];
        assert_eq!(r.param_name(), "slug");
        assert!(matches!(
            &r.constraints()[0],
            Constraint::Param { name, regex } if name == "slug" && regex == "[a-z-]+"
        ));
        assert_eq!(r.default_params(), &[("format", "json")]);
    }

    #[test]
    fn redirect_and_mount() {
        let mut routes = RouteSet::new();
        routes.redirect("/articles/{id}", "/posts/{id}", 301);
        routes.namespace("admin", |admin| {
            admin.mount("/jobs", Router::new());
        });
        routes.mount_service(
            "/static",
            tower::service_fn(|_req| async {
                Ok::<_, std::convert::Infallible>(axum::response::Response::new(
                    axum::body::Body::empty(),
                ))
            }),
        );
        let routes = routes.into_routes();
        match routes[0].endpoint() {
            Endpoint::Redirect(r) => {
                assert_eq!(r.to().as_str(), "/posts/{id}");
                assert_eq!(r.status(), 301);
            }
            _ => panic!("expected a redirect"),
        }
        assert_eq!(routes[0].verbs(), Verbs::GET);
        assert_eq!(routes[0].to_action(), "");
        assert!(matches!(routes[1].endpoint(), Endpoint::Mount(_)));
        assert_eq!(routes[1].path().as_str(), "/admin/jobs");
        assert!(routes[1].verbs().is_any());
        assert!(matches!(routes[2].endpoint(), Endpoint::Mount(_)));
    }

    #[test]
    fn remove_and_replace_by_name() {
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index).name("posts");
        routes.get("/posts/{id}", posts::show).name("post");

        let replaced = routes.replace("post", posts::show_v2).unwrap();
        assert_eq!(replaced.action(), "show_v2");
        assert_eq!(replaced.path().as_str(), "/posts/{id}");

        let removed = routes.remove("posts").unwrap();
        assert_eq!(removed.action(), "index");
        assert_eq!(routes.len(), 1);

        let err = routes.remove("nope").unwrap_err().to_string();
        assert!(err.contains("`nope`") && err.contains("post"), "{err}");
        assert!(routes.replace("nope", posts::show).is_err());
        assert!(routes.find("post").is_some());
    }

    #[test]
    fn remove_inside_a_scope_keeps_the_scope_right() {
        let mut routes = RouteSet::new();
        routes.get("/a", posts::index).name("a");
        routes.namespace("admin", |admin| {
            admin.get("/b", posts::index).name("b");
            admin.remove("a").unwrap();
            admin.get("/c", posts::index).name("c");
        });
        let names: Vec<_> = routes
            .into_routes()
            .iter()
            .map(|r| r.route_name().unwrap().to_string())
            .collect();
        assert_eq!(names, vec!["admin_b", "admin_c"]);
    }

    #[tokio::test]
    async fn a_handler_route_builds_its_method_router() {
        use tower::ServiceExt;
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index);
        let route = &routes.entries()[0];
        let Endpoint::Handler(h) = route.endpoint() else {
            panic!("expected a handler")
        };
        assert!(h.type_name().ends_with("posts::index"));
        let method = h.method_router(route.verbs());
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let app: Router = Router::new()
            .route(route.path().as_str(), method)
            .with_state(ctx);
        let res = app
            .clone()
            .oneshot(
                axum::http::Request::get("/posts")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), 200);
        let res = app
            .oneshot(
                axum::http::Request::post("/posts")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), 405);
    }
}
