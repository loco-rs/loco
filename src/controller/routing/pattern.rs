//! A route's path, parsed into segments once: `/api/posts/{id}`.
//!
//! The syntax is axum's: `{id}` is a parameter, `{*path}` a glob that takes
//! the rest of the path, `{{` and `}}` are literal braces. A parameter fills a
//! whole segment. Problems (a `:id` left from axum 0.7, a glob that is not
//! last, a parameter named twice) are kept on the pattern, not raised, so the
//! route check can report every one of them at once.

use std::fmt::{self, Write as _};

/// One `/`-separated piece of a [`Pattern`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    /// Literal text: `posts`.
    Static(String),
    /// A parameter that fills the segment: `{id}`.
    Param(String),
    /// A glob that takes the rest of the path: `{*path}`.
    Glob(String),
}

/// A route path, normalized and parsed: a leading `/`, no trailing `/`
/// (except the root), no empty segments.
#[derive(Clone, PartialEq, Eq)]
pub struct Pattern {
    raw: String,
    segments: Vec<Segment>,
    problems: Vec<String>,
}

impl Pattern {
    /// Parses `path`. `posts/{id}/` and `/posts//{id}` both become
    /// `/posts/{id}`.
    #[must_use]
    pub fn parse(path: &str) -> Self {
        let mut raw = String::with_capacity(path.len() + 1);
        let mut segments = Vec::new();
        let mut problems = Vec::new();
        for piece in path.split('/').filter(|s| !s.is_empty()) {
            raw.push('/');
            raw.push_str(piece);
            segments.push(parse_segment(piece, &mut problems));
        }
        if raw.is_empty() {
            raw.push('/');
        }
        let mut seen: Vec<&str> = Vec::new();
        for (i, segment) in segments.iter().enumerate() {
            match segment {
                Segment::Glob(name) if i + 1 != segments.len() => {
                    problems.push(format!("the glob `{{*{name}}}` must be the last segment"));
                }
                Segment::Param(name) | Segment::Glob(name) => {
                    if seen.contains(&name.as_str()) {
                        problems.push(format!("the parameter `{name}` appears twice"));
                    }
                    seen.push(name);
                }
                Segment::Static(_) => {}
            }
        }
        Self {
            raw,
            segments,
            problems,
        }
    }

    /// The root path, `/`.
    #[must_use]
    pub fn root() -> Self {
        Self::parse("/")
    }

    /// The path as axum receives it: `/api/posts/{id}`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// The segments, in order. The root has none.
    #[must_use]
    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// The parameter names, in order: `["post_id", "id"]`.
    pub fn params(&self) -> impl Iterator<Item = &str> {
        self.segments.iter().filter_map(|s| match s {
            Segment::Param(name) | Segment::Glob(name) => Some(name.as_str()),
            Segment::Static(_) => None,
        })
    }

    /// Whether the path has a parameter named `name`.
    #[must_use]
    pub fn has_param(&self, name: &str) -> bool {
        self.params().any(|p| p == name)
    }

    /// Whether the path has no parameter.
    #[must_use]
    pub fn is_static(&self) -> bool {
        self.params().next().is_none()
    }

    /// What is wrong with the path, one message each; empty when nothing is.
    #[must_use]
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// This path under `prefix`: `/posts` under `/api` is `/api/posts`.
    #[must_use]
    pub fn under(&self, prefix: &Self) -> Self {
        if prefix.segments.is_empty() {
            return self.clone();
        }
        if self.segments.is_empty() {
            return prefix.clone();
        }
        Self::parse(&format!("{}{}", prefix.raw, self.raw))
    }

    /// The path with each parameter filled by `value(name)`, percent-encoded.
    /// A glob keeps its `/`s.
    ///
    /// # Errors
    ///
    /// The name of the first parameter `value` has no (or an empty) value
    /// for.
    pub fn fill<F>(&self, mut value: F) -> Result<String, String>
    where
        F: FnMut(&str) -> Option<String>,
    {
        if self.segments.is_empty() {
            return Ok("/".to_string());
        }
        let mut out = String::with_capacity(self.raw.len());
        for segment in &self.segments {
            out.push('/');
            match segment {
                Segment::Static(text) => out.push_str(text),
                Segment::Param(name) | Segment::Glob(name) => {
                    let glob = matches!(segment, Segment::Glob(_));
                    match value(name) {
                        Some(v) if !v.is_empty() => encode(&v, glob, &mut out),
                        _ => return Err(name.clone()),
                    }
                }
            }
        }
        Ok(out)
    }
}

fn parse_segment(piece: &str, problems: &mut Vec<String>) -> Segment {
    if let Some(inner) = piece
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .filter(|inner| !inner.contains(['{', '}']))
    {
        let (glob, name) = inner
            .strip_prefix('*')
            .map_or((false, inner), |name| (true, name));
        if name.is_empty() {
            problems.push(format!("`{piece}` has no parameter name"));
        }
        return if glob {
            Segment::Glob(name.to_string())
        } else {
            Segment::Param(name.to_string())
        };
    }
    if let Some(name) = piece.strip_prefix(':') {
        problems.push(format!(
            "`{piece}` is axum 0.7 syntax; write `{{{name}}}` for a parameter"
        ));
    } else if let Some(name) = piece.strip_prefix('*') {
        problems.push(format!(
            "`{piece}` is axum 0.7 syntax; write `{{*{name}}}` for a glob"
        ));
    }
    let literal = piece.replace("{{", "\u{0}").replace("}}", "\u{1}");
    if literal.contains(['{', '}']) {
        problems.push(format!(
            "`{piece}`: a parameter must fill a whole segment (`{{id}}`, not `{{id}}.json`)"
        ));
    }
    // The router compares the path as it was sent, and there these are encoded.
    if piece.contains(|c: char| !c.is_ascii_graphic() || matches!(c, '?' | '#')) {
        let mut sent = String::new();
        encode(piece, false, &mut sent);
        problems.push(format!(
            "`{piece}` never matches: a browser sends it as `{sent}`, so write that; a query is \
             no part of a route"
        ));
    }
    Segment::Static(literal.replace('\u{0}', "{").replace('\u{1}', "}"))
}

/// Percent-encodes `value` as a path segment (RFC 3986 `pchar`); with
/// `keep_slash`, `/` stays as is.
fn encode(value: &str, keep_slash: bool, out: &mut String) {
    for byte in value.bytes() {
        let keep = byte.is_ascii_alphanumeric()
            || b"-._~!$&'()*+,;=:@".contains(&byte)
            || (keep_slash && byte == b'/');
        if keep {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

impl fmt::Debug for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Pattern({:?})", self.raw)
    }
}

impl From<&str> for Pattern {
    fn from(path: &str) -> Self {
        Self::parse(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_slashes() {
        assert_eq!(Pattern::parse("posts/{id}/").as_str(), "/posts/{id}");
        assert_eq!(Pattern::parse("//posts//{id}").as_str(), "/posts/{id}");
        assert_eq!(Pattern::parse("").as_str(), "/");
        assert_eq!(Pattern::parse("/").as_str(), "/");
        assert!(Pattern::root().segments().is_empty());
    }

    #[test]
    fn parses_params_and_globs() {
        let p = Pattern::parse("/posts/{post_id}/files/{*path}");
        assert_eq!(
            p.segments(),
            &[
                Segment::Static("posts".into()),
                Segment::Param("post_id".into()),
                Segment::Static("files".into()),
                Segment::Glob("path".into()),
            ]
        );
        assert_eq!(p.params().collect::<Vec<_>>(), vec!["post_id", "path"]);
        assert!(p.problems().is_empty());
        assert!(!p.is_static());
        assert!(Pattern::parse("/about").is_static());
    }

    #[test]
    fn keeps_problems_for_the_check() {
        assert_eq!(Pattern::parse("/posts/:id").problems().len(), 1);
        assert_eq!(Pattern::parse("/files/*path").problems().len(), 1);
        assert_eq!(Pattern::parse("/{*rest}/edit").problems().len(), 1);
        assert_eq!(Pattern::parse("/{id}/{id}").problems().len(), 1);
        assert_eq!(Pattern::parse("/{id}.json").problems().len(), 1);
        assert_eq!(Pattern::parse("/{}").problems().len(), 1);
        // A browser never sends these in a path as they are.
        for never in ["/a b", "/ünï", "/a?b=1", "/a#b", "/a\tb"] {
            assert_eq!(Pattern::parse(never).problems().len(), 1, "{never}");
        }
        let problems = Pattern::parse("/ü b").problems().join("");
        assert!(problems.contains("`%C3%BC%20b`"), "{problems}");
        assert!(Pattern::parse("/%C3%BC%20b").problems().is_empty());
    }

    #[test]
    fn doubled_braces_are_literal() {
        let p = Pattern::parse("/a{{b}}");
        assert!(p.problems().is_empty());
        assert_eq!(p.segments(), &[Segment::Static("a{b}".into())]);
    }

    #[test]
    fn joins_under_a_prefix() {
        let api = Pattern::parse("/api");
        assert_eq!(Pattern::parse("/posts").under(&api).as_str(), "/api/posts");
        assert_eq!(Pattern::root().under(&api).as_str(), "/api");
        assert_eq!(api.under(&Pattern::root()).as_str(), "/api");
    }

    #[test]
    fn fills_and_encodes() {
        let p = Pattern::parse("/posts/{id}/files/{*path}");
        let url = p
            .fill(|name| match name {
                "id" => Some("a b/c".to_string()),
                "path" => Some("x/y z".to_string()),
                _ => None,
            })
            .unwrap();
        assert_eq!(url, "/posts/a%20b%2Fc/files/x/y%20z");
        assert_eq!(p.fill(|_| None), Err("id".to_string()));
        assert_eq!(Pattern::root().fill(|_| None), Ok("/".to_string()));
    }
}
