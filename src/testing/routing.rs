//! Route assertions, Rails' `assert_recognizes`, `assert_generates` and
//! `assert_routing`: they read the same [`RouteTable`] the app serves from.
//!
//! ```rust,ignore
//! use loco_rs::testing::prelude::*;
//!
//! #[test]
//! fn posts_routes() {
//!     let table = RouteTable::from_routes(&routes());
//!     assert_recognizes(&table, (Method::GET, "/posts/7"), posts::show, [("id", "7")]);
//!     assert_generates(&table, "/posts/7", posts::show, [("id", "7")]);
//!     assert_routing(&table, (Method::GET, "/posts/7"), posts::show, [("id", "7")]);
//! }
//! ```

use axum::http::Method;

use crate::{
    app::AppContext,
    controller::{
        routing::{HandlerTarget, RouteTable},
        PathArgs,
    },
};

/// Asserts that `method` at `path` runs `handler` with exactly `params` in
/// its path.
///
/// # Panics
///
/// When no route answers, another handler does, or the values differ; the
/// message says which.
#[track_caller]
pub fn assert_recognizes<H, T, const N: usize>(
    table: &RouteTable,
    (method, path): (Method, &str),
    handler: H,
    params: [(&str, &str); N],
) where
    H: axum::handler::Handler<T, AppContext>,
    T: 'static,
{
    let target = HandlerTarget::of(handler);
    let Some(hit) = table.recognize(&method, path) else {
        panic!("no route answers {method} {path}");
    };
    assert!(
        hit.route().handler_id() == Some(target.id()),
        "{method} {path} runs `{}`, not `{}`",
        hit.route().to_action(),
        target.type_name()
    );
    let route = hit.route();
    let mut got: Vec<(&str, &str)> = hit
        .params()
        .iter()
        .filter(|(name, _)| route.path().has_param(name))
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let mut want = params.to_vec();
    got.sort_unstable();
    want.sort_unstable();
    assert_eq!(
        got, want,
        "{method} {path} was recognized with other parameters"
    );
}

/// Asserts that `handler` filled with `params` builds `path`.
///
/// # Panics
///
/// When the path cannot be built, or is another one.
#[track_caller]
pub fn assert_generates<H, T, const N: usize>(
    table: &RouteTable,
    path: &str,
    handler: H,
    params: [(&str, &str); N],
) where
    H: axum::handler::Handler<T, AppContext>,
    T: 'static,
{
    let built = if N == 0 {
        table.path(handler, PathArgs::none())
    } else {
        table.path(handler, PathArgs::named(params))
    };
    match built {
        Ok(built) => assert_eq!(built, path, "the handler builds another path"),
        Err(err) => panic!("cannot build {path}: {err}"),
    }
}

/// Both directions: `method path` runs `handler` with `params`, and
/// `handler` with `params` builds `path`.
///
/// # Panics
///
/// As [`assert_recognizes`] and [`assert_generates`].
#[track_caller]
pub fn assert_routing<H, T, const N: usize>(
    table: &RouteTable,
    (method, path): (Method, &str),
    handler: H,
    params: [(&str, &str); N],
) where
    H: axum::handler::Handler<T, AppContext> + Clone,
    T: 'static,
{
    assert_recognizes(table, (method, path), handler.clone(), params);
    assert_generates(table, path, handler, params);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::routing::RouteSet;

    mod controllers {
        pub mod posts {
            pub async fn show() -> &'static str {
                ""
            }
            pub async fn index() -> &'static str {
                ""
            }
        }
    }
    use controllers::posts;

    fn table() -> RouteTable {
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index);
        routes.get("/posts/{id}", posts::show);
        RouteTable::from_routes(&routes)
    }

    #[test]
    fn passes_when_the_table_agrees() {
        let table = table();
        assert_routing(
            &table,
            (Method::GET, "/posts/7"),
            posts::show,
            [("id", "7")],
        );
        assert_routing(&table, (Method::GET, "/posts"), posts::index, []);
    }

    #[test]
    #[should_panic(expected = "runs `posts#show`")]
    fn names_the_handler_that_answers_instead() {
        assert_recognizes(&table(), (Method::GET, "/posts/7"), posts::index, []);
    }

    #[test]
    #[should_panic(expected = "no route answers POST /posts")]
    fn fails_when_no_route_answers() {
        assert_recognizes(&table(), (Method::POST, "/posts"), posts::index, []);
    }

    #[test]
    #[should_panic(expected = "other parameters")]
    fn fails_on_other_values() {
        assert_recognizes(
            &table(),
            (Method::GET, "/posts/7"),
            posts::show,
            [("id", "8")],
        );
    }

    #[test]
    #[should_panic(expected = "builds another path")]
    fn fails_when_the_built_path_differs() {
        assert_generates(&table(), "/posts/8", posts::show, [("id", "7")]);
    }
}
