//! `Record<T>`: the record named by the request's path, loaded once.
//!
//! Rails' `before_action :set_post`: it reads the route's key parameter,
//! finds the record and answers `404` when there is none. A handler that
//! takes it gets the record; one that does not never pays for the lookup.
//!
//! ```rust,ignore (needs an app)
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
use loco_orm::{
    types::{LogicalType, SqlType},
    Keyed,
};

use crate::{controller::RouteInfo, Error};

/// The record whose key is in the request's path, found by primary key.
///
/// An integer key is read from the front of the parameter, as Rails does, so
/// a path made from a record's `to_param` finds it: `/posts/1-first-post` is
/// post 1. Any other key is the whole parameter.
///
/// A key that does not parse as the model's key type (`/posts/abc` for an
/// integer key) and a key with no row both answer `404`, as Rails'
/// `RecordNotFound`; one that is not UTF-8 answers `400`. A route with no
/// such path parameter is refused at boot.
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
            .map_err(|err| Error::BadRequest(err.to_string()))?;
        let raw = params
            .iter()
            .find_map(|(key, value)| (key == name).then(|| value.to_owned()))
            .ok_or_else(|| {
                let message = format!("the route has no `{{{name}}}` path parameter for Record");
                tracing::error!("{message}");
                Error::Message(message)
            })?;
        let key = parse_key::<T::Key>(&raw).ok_or(Error::NotFound)?;
        Ok(Self(T::find(key).await?))
    }
}

fn parse_key<K: FromStr + SqlType>(raw: &str) -> Option<K> {
    // PostgreSQL has no text with a NUL, so no key has one.
    if raw.contains('\0') {
        return None;
    }
    if let Ok(key) = raw.parse() {
        return Some(key);
    }
    match K::LOGICAL {
        LogicalType::SmallInt | LogicalType::Integer | LogicalType::BigInt => {
            leading_integer(raw)?.parse().ok()
        }
        _ => None,
    }
}

/// The integer `text` starts with: Ruby's `String#to_i`, but `None` where
/// that gives 0 for a text that starts with none.
fn leading_integer(text: &str) -> Option<String> {
    let text = text.trim_ascii_start();
    let (sign, rest) = text.strip_prefix('-').map_or_else(
        || ("", text.strip_prefix('+').unwrap_or(text)),
        |rest| ("-", rest),
    );
    let mut digits = String::from(sign);
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if c != '_'
            || digits.len() == sign.len()
            || !chars.peek().is_some_and(char::is_ascii_digit)
        {
            // One underscore may stand between two digits.
            break;
        }
    }
    (digits.len() > sign.len()).then_some(digits)
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, Router};
    use loco_orm::{model, Id};
    use tower::ServiceExt;

    use super::*;
    use crate::{
        controller::{format, RouteSet},
        prelude::Response,
        tests_cfg, Result,
    };

    #[model(crate = loco_orm)]
    pub struct Note {
        pub id: Id<Note>,
        pub title: String,
    }

    #[model(crate = loco_orm)]
    pub struct Tag {
        pub id: Id<Tag, String>,
        pub title: String,
    }

    async fn tag(Record(tag): Record<Tag>) -> Result<Response> {
        format::text(&tag.title)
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
        for sql in [
            "CREATE TABLE tags (id text primary key not null, title text not null)",
            "INSERT INTO tags (id, title) VALUES ('1', 'one')",
        ] {
            ctx.db.raw_connection().execute(sql).await.expect("tags");
        }
        let mut routes = RouteSet::new();
        routes.get("/notes/{id}", show);
        routes.get("/by/{note_id}", show).param("note_id");
        routes.get("/tags/{id}", tag);
        crate::boot::build_router::<tests_cfg::db::AppHook>(routes, ctx, Router::new())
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
    async fn an_integer_key_is_read_from_the_front_of_a_to_param_id() {
        let router = router().await;
        for path in [
            "/notes/1-first-note",
            "/notes/1.json",
            "/notes/01",
            "/notes/+1",
            "/notes/1/",
        ] {
            assert_eq!(
                get_path(&router, path).await,
                (200, "first".into()),
                "{path}"
            );
        }
        for path in [
            "/notes/-first",
            "/notes/first-1",
            "/notes/99999999999999999999",
            "/notes/99999999999999999999-a",
            "/notes/%D9%A1",
        ] {
            assert_eq!(get_path(&router, path).await.0, 404, "{path}");
        }
    }

    #[test]
    fn a_leading_integer_is_what_ruby_reads() {
        for (text, integer) in [
            ("1-plain", Some("1")),
            (" -7x", Some("-7")),
            ("1_000 things", Some("1000")),
            ("1__0", Some("1")),
            ("1_", Some("1")),
            ("_1", None),
            ("+-1", None),
            ("x1", None),
            ("", None),
        ] {
            assert_eq!(leading_integer(text).as_deref(), integer, "{text:?}");
        }
    }

    #[tokio::test]
    async fn a_text_key_is_compared_whole() {
        let router = router().await;
        assert_eq!(get_path(&router, "/tags/1").await, (200, "one".into()));
        assert_eq!(get_path(&router, "/tags/1-plain").await.0, 404);
    }

    #[tokio::test]
    async fn a_key_that_is_not_utf8_is_a_400() {
        let router = router().await;
        assert_eq!(get_path(&router, "/notes/%FF").await.0, 400);
        assert_eq!(get_path(&router, "/tags/%FF").await.0, 400);
        assert_eq!(get_path(&router, "/tags/a%00").await.0, 404);
    }
}
