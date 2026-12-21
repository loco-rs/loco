//! Detect a content type and format and responds accordingly
use axum::{
    extract::FromRequestParts,
    http::{
        header::{HeaderMap, ACCEPT, CONTENT_TYPE},
        request::Parts,
    },
};
use serde::{Deserialize, Serialize};

use crate::{controller::RouteInfo, Error};

#[derive(Debug, Deserialize, Serialize)]
pub struct Format(pub RespondTo);

/// The format a request asked for.
///
/// Read from the route's `format` default
/// (`route.defaults([("format", "json")])`), then `Content-Type`, then
/// `Accept`. A middleware can decide it instead by inserting a `RespondTo` into the request extensions, which is
/// how [`respond_to`](super::respond_to) marks `/posts/1.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub enum RespondTo {
    None,
    Html,
    Json,
    Xml,
    Other(String),
}

fn detect_format(content_type: &str) -> RespondTo {
    if content_type.starts_with("application/json") {
        RespondTo::Json
    } else if content_type.starts_with("text/html") {
        RespondTo::Html
    } else if content_type.starts_with("text/xml")
        || content_type.starts_with("application/xml")
        || content_type.starts_with("application/xhtml")
    {
        RespondTo::Xml
    } else {
        RespondTo::Other(content_type.to_string())
    }
}

pub fn get_respond_to(headers: &HeaderMap) -> RespondTo {
    #[allow(clippy::option_if_let_else)]
    if let Some(content_type) = headers.get(CONTENT_TYPE).and_then(|h| h.to_str().ok()) {
        detect_format(content_type)
    } else if let Some(content_type) = headers.get(ACCEPT).and_then(|h| h.to_str().ok()) {
        detect_format(content_type)
    } else {
        RespondTo::None
    }
}

fn respond_to_of(parts: &Parts) -> RespondTo {
    parts
        .extensions
        .get::<RespondTo>()
        .cloned()
        .or_else(|| {
            RouteInfo::of(parts)?
                .default_param("format")
                .map(named_format)
        })
        .unwrap_or_else(|| get_respond_to(&parts.headers))
}

/// A route's `format` default: `"json"`, `"html"`, `"xml"`.
fn named_format(name: &str) -> RespondTo {
    match name {
        "json" => RespondTo::Json,
        "html" => RespondTo::Html,
        "xml" => RespondTo::Xml,
        other => RespondTo::Other(other.to_string()),
    }
}

impl<S> FromRequestParts<S> for Format
where
    S: Send + Sync,
{
    type Rejection = Error;

    // Header inspection only — see `extractor/auth.rs` for why the `async fn`
    // shape stays anyway.
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Error> {
        Ok(Self(respond_to_of(parts)))
    }
}

impl<S> FromRequestParts<S> for RespondTo
where
    S: Send + Sync,
{
    type Rejection = Error;

    // As above.
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Error> {
        Ok(respond_to_of(parts))
    }
}
