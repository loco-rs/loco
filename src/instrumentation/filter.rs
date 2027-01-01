//! Which parameter and column names are hidden from logs and the debug page
//! (Rails' `filter_parameters`).

use std::borrow::Cow;

use axum::{
    extract::{MatchedPath, OriginalUri},
    http::{Extensions, Uri},
};
use serde_json::Value;

use crate::logger::filter::ParameterFilter;
pub use crate::logger::filter::FILTERED;

/// Whether `logger.filter_parameters` hides the value of `name`.
pub fn is_filtered(name: &str) -> bool {
    crate::logger::filter::current().matches(name)
}

/// `value` with every filtered member replaced, at any depth.
pub fn filtered(mut value: Value) -> Value {
    mask(&mut value, &mut |_| {});
    value
}

/// Replaces every filtered member of `value`, at any depth, and gives each
/// one replaced to `hidden`.
pub(super) fn mask(value: &mut Value, hidden: &mut impl FnMut(&Value)) {
    fn walk(filter: &ParameterFilter, value: &mut Value, hidden: &mut impl FnMut(&Value)) {
        match value {
            Value::Object(fields) => {
                for (name, value) in fields {
                    if filter.matches(name) {
                        hidden(value);
                        *value = Value::String(FILTERED.to_string());
                    } else {
                        walk(filter, value, hidden);
                    }
                }
            }
            Value::Array(items) => {
                for item in items {
                    walk(filter, item, hidden);
                }
            }
            _ => {}
        }
    }
    walk(&crate::logger::filter::current(), value, hidden);
}

/// A request's path and query as they may be logged: the values of filtered
/// path parameters (`/reset/{token}`) and query parameters are replaced.
pub fn uri_parts<'a>(uri: &'a Uri, extensions: &'a Extensions) -> Cow<'a, str> {
    let uri = extensions
        .get::<OriginalUri>()
        .map_or(uri, |original| &original.0);
    uri_text(uri, extensions.get())
}

/// The path and query of `uri`, which took the route of `pattern`, safe to log.
pub fn uri_text<'a>(uri: &'a Uri, pattern: Option<&MatchedPath>) -> Cow<'a, str> {
    let masked = match pattern {
        Some(pattern) if has_filtered_param(pattern.as_str()) => {
            Cow::Owned(segments(uri.path(), pattern.as_str()))
        }
        _ => Cow::Borrowed(uri.path()),
    };
    match uri.query() {
        None | Some("") => masked,
        query => Cow::Owned(path(&masked, query)),
    }
}

/// Whether a route's `pattern` may name a filtered parameter.
pub(super) fn has_filtered_param(pattern: &str) -> bool {
    pattern.contains('{') && is_filtered(pattern)
}

/// `path` with each segment that fills a filtered parameter of the route's
/// `pattern` replaced. Segments are matched by position, so an encoded value
/// is hidden too; from the end, as a mounted route's pattern has no prefix.
fn segments(path: &str, pattern: &str) -> String {
    let mut segments: Vec<&str> = path.split('/').collect();
    let pattern: Vec<&str> = pattern.split('/').collect();
    let wildcard = pattern.iter().position(|part| part.starts_with("{*"));
    let offset = match wildcard {
        Some(_) => 0,
        None => segments.len().saturating_sub(pattern.len()),
    };
    for (at, part) in pattern.iter().enumerate() {
        let Some(name) = part.strip_prefix('{').and_then(|p| p.split_once('}')) else {
            continue;
        };
        if !is_filtered(name.0) {
            continue;
        }
        let from = offset + at;
        let to = if wildcard == Some(at) {
            segments.len()
        } else {
            from + 1
        };
        for segment in segments.iter_mut().take(to).skip(from) {
            if !segment.is_empty() {
                *segment = FILTERED;
            }
        }
    }
    segments.join("/")
}

/// A path with the filtered values of its query string replaced.
pub fn path(path: &str, query: Option<&str>) -> String {
    let Some(query) = query.filter(|q| !q.is_empty()) else {
        return path.to_string();
    };
    let filter = crate::logger::filter::current();
    let mut shown = String::with_capacity(path.len() + 1 + query.len() + FILTERED.len());
    shown.push_str(path);
    let mut mark = '?';
    for pair in query.split('&') {
        shown.push(std::mem::replace(&mut mark, '&'));
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let hidden = !value.is_empty()
            && if name.contains(['%', '+']) {
                url::form_urlencoded::parse(name.as_bytes())
                    .next()
                    .is_some_and(|(name, _)| filter.matches(&name))
            } else {
                filter.matches(name)
            };
        if hidden {
            shown.push_str(name);
            shown.push('=');
            shown.push_str(FILTERED);
        } else {
            // A URL in a value has parameters of its own: `?return_to=/a%3Ftoken%3D..`.
            shown.push_str(&filter.line(pair));
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn hides_secrets_at_any_depth() {
        assert_eq!(
            filtered(json!({"user": {"Password": "x", "name": "a"}, "items": [{"api_key": 1}]})),
            json!({"user": {"Password": FILTERED, "name": "a"}, "items": [{"api_key": FILTERED}]})
        );
        assert_eq!(
            path("/a", Some("token=abc&page=2")),
            "/a?token=[FILTERED]&page=2"
        );
        assert_eq!(path("/a", None), "/a");
        for (query, shown) in [
            (
                "return_to=/n%3Ftoken%3Dabc%26password%3Dx%26page%3D2",
                "return_to=/n%3Ftoken%3D[FILTERED]%26password%3D[FILTERED]%26page%3D2",
            ),
            (
                "to=%2Fin%3fto%3d%252Fn%253Fa%253D1%2526token%253Dabc%2526b%253D2%26c%3d3",
                "to=%2Fin%3fto%3d%252Fn%253Fa%253D1%2526token%253D[FILTERED]%2526b%253D2%26c%3d3",
            ),
            ("to=/token%26page%3D2&q=1", "to=/token%26page%3D2&q=1"),
            ("to=/n%3Ftoken%3D&q=1", "to=/n%3Ftoken%3D&q=1"),
        ] {
            assert_eq!(path("/a", Some(query)), format!("/a?{shown}"));
            // Filtered again, as by the log's own filter, it stays as it is.
            assert_eq!(path("/a", Some(shown)), format!("/a?{shown}"));
        }
        assert_eq!(
            segments("/u/7/reset/ab%2Bc", "/u/{id}/reset/{reset_token}"),
            "/u/7/reset/[FILTERED]"
        );
        assert_eq!(
            segments("/admin/verify/abc", "/verify/{token}"),
            "/admin/verify/[FILTERED]"
        );
        assert_eq!(
            segments("/f/a/b", "/f/{*secret}"),
            "/f/[FILTERED]/[FILTERED]"
        );
    }
}
