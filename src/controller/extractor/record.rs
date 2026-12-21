//! `Record<T>`: the record named by the request's path, loaded once.
//!
//! Rails' `before_action :set_post`: it reads the route's key parameter,
//! finds the record and answers `404` when there is none. A handler that
//! takes it gets the record; one that does not never pays for the lookup.
//!
//! ```rust,ignore
//! use loco_rs::prelude::*;
//!
//! pub async fn update(Record(post): Record<Post>, Json(params): Json<PostParams>) -> Result<Response> {
//!     let post = post.revise(&params.title, &params.body).await?;
//!     format::json(PostView::new(&post))
//! }
//! ```
//!
//! The key is the path parameter the matched route names
//! ([`RouteInfo::param`]; `id` for a route that names none, as in Rails). It
//! finds by primary key only. A load through a scope (`Post::published()`) or
//! by another column is a plain `find` in the action.

use std::str::FromStr;

use axum::{
    extract::{FromRequestParts, RawPathParams},
    http::request::Parts,
};
use loco_orm::Keyed;

use crate::{controller::RouteInfo, Error};

/// The record whose key is in the request's path, found by primary key.
///
/// A key that does not parse as the model's key type (`/posts/abc` for an
/// integer key) and a key with no row both answer `404`, as Rails'
/// `RecordNotFound`. A route with no such path parameter is a programming
/// error and answers `500`.
#[derive(Debug, Clone)]
pub struct Record<T>(pub T);

impl<S, T> FromRequestParts<S> for Record<T>
where
    S: Send + Sync,
    T: Keyed + Send + 'static,
    T::Key: FromStr + Send,
{
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let name = RouteInfo::of(parts).map_or("id", RouteInfo::param);
        let params = RawPathParams::from_request_parts(parts, state)
            .await
            .map_err(|err| Error::Message(err.to_string()))?;
        let raw = params
            .iter()
            .find_map(|(key, value)| (key == name).then(|| value.to_owned()))
            .ok_or_else(|| {
                let message = format!("the route has no `{{{name}}}` path parameter for Record");
                tracing::error!("{message}");
                Error::Message(message)
            })?;
        let key = raw.parse::<T::Key>().map_err(|_| Error::NotFound)?;
        Ok(Self(T::find(key).await?))
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, routing::get, Router};
    use loco_orm::{model, Id};
    use tower::ServiceExt;

    use super::*;
    use crate::{
        controller::{format, route_info::with_route_info, AppRoutes, Routes},
        prelude::Response,
        tests_cfg, Result,
    };

    #[model(crate = loco_orm)]
    pub struct Note {
        pub id: Id<Note>,
        pub title: String,
    }

    async fn show(Record(note): Record<Note>) -> Result<Response> {
        format::text(&note.title)
    }

    async fn router() -> Router {
        let ctx = tests_cfg::app::get_app_context().await;
        ctx.db
            .raw_connection()
            .execute(
                "CREATE TABLE notes (id integer primary key autoincrement, title text not null)",
            )
            .await
            .expect("create notes");
        ctx.db
            .raw_connection()
            .execute("INSERT INTO notes (title) VALUES ('first')")
            .await
            .expect("insert");
        let by_name = with_route_info(
            get(show),
            Some(RouteInfo::new("notes", "show").with_param("note_id")),
        );
        AppRoutes::empty()
            .add_route(
                Routes::new()
                    .add("/notes/{id}", get(show))
                    .add("/by/{note_id}", by_name)
                    .add("/none/{slug}", get(show)),
            )
            .to_router::<tests_cfg::db::AppHook>(ctx, Router::new())
            .expect("router")
    }

    async fn get_path(router: &Router, path: &str) -> (u16, String) {
        let res = router
            .clone()
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = res.status().as_u16();
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn loads_the_record_the_path_names() {
        let router = router().await;
        assert_eq!(get_path(&router, "/notes/1").await, (200, "first".into()));
    }

    #[tokio::test]
    async fn a_missing_or_malformed_key_is_a_404() {
        let router = router().await;
        assert_eq!(get_path(&router, "/notes/99").await.0, 404);
        assert_eq!(get_path(&router, "/notes/abc").await.0, 404);
    }

    #[tokio::test]
    async fn reads_the_key_from_the_parameter_the_route_names() {
        let router = router().await;
        assert_eq!(get_path(&router, "/by/1").await, (200, "first".into()));
    }

    #[tokio::test]
    async fn a_route_without_the_key_parameter_is_a_500() {
        let router = router().await;
        assert_eq!(get_path(&router, "/none/1").await.0, 500);
    }
}
