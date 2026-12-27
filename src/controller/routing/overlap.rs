//! Which routes match the same requests, and which of them runs. Rails takes the first that is
//! drawn; the router takes the most specific one: at the first segment where two routes differ, text
//! wins over a parameter, and a parameter over a glob.

use std::cmp::Ordering;

use regex::Regex;

use super::{
    compile::anchored,
    pattern::Segment,
    route::{Constraint, Endpoint, Route},
};

/// What a route matches.
pub(super) struct Shape<'a> {
    segments: &'a [Segment],
    /// A mount: everything below its path too.
    open: bool,
    /// The constraints on parameters.
    regexes: Vec<(&'a str, Regex)>,
    subdomain: Option<&'a str>,
}

/// One place of a path: a segment, or what follows a mount's path.
enum Place<'a> {
    Segment(&'a Segment),
    Tail,
    End,
}

impl Place<'_> {
    const fn rank(&self) -> u8 {
        match self {
            Self::End => 0,
            Self::Segment(Segment::Static(_)) => 1,
            Self::Segment(Segment::Param(_)) => 2,
            Self::Segment(Segment::Glob(_)) => 3,
            Self::Tail => 4,
        }
    }

    const fn is_rest(&self) -> bool {
        matches!(self, Self::Segment(Segment::Glob(_)) | Self::Tail)
    }
}

impl<'a> Shape<'a> {
    pub(super) fn of(route: &'a Route) -> Self {
        let mut regexes = Vec::new();
        let mut subdomain = None;
        for constraint in route.constraints() {
            match constraint {
                Constraint::Param { name, regex } => {
                    regexes.extend(anchored(regex).ok().map(|regex| (&**name, regex)));
                }
                Constraint::Subdomain(name) => subdomain = Some(&**name),
                Constraint::Request(_) => {}
            }
        }
        Self {
            segments: route.path().segments(),
            open: matches!(route.endpoint(), Endpoint::Mount(_)),
            regexes,
            subdomain,
        }
    }

    /// What the path of `route` matches, whatever its constraints say.
    pub(super) fn of_path(route: &'a Route) -> Self {
        Self {
            segments: route.path().segments(),
            open: matches!(route.endpoint(), Endpoint::Mount(_)),
            regexes: Vec::new(),
            subdomain: None,
        }
    }

    fn place(&self, n: usize) -> Place<'a> {
        match self.segments.get(n) {
            Some(segment) => Place::Segment(segment),
            None if self.open => Place::Tail,
            None => Place::End,
        }
    }

    fn admits(&self, param: &str, value: &str) -> bool {
        self.regexes
            .iter()
            .filter(|(name, _)| *name == param)
            .all(|(_, regex)| regex.is_match(value))
    }

    /// A path both match, when there is one. Two constraints on one place are taken to agree.
    pub(super) fn meets(&self, other: &Self) -> Option<String> {
        if let (Some(a), Some(b)) = (self.subdomain, other.subdomain)
            && a != b
        {
            return None;
        }
        let mut path = String::new();
        for n in 0.. {
            let (a, b) = (self.place(n), other.place(n));
            match (&a, &b) {
                (Place::End | Place::Tail, Place::End | Place::Tail) => break,
                (Place::End, _) | (_, Place::End) => return None,
                _ => {}
            }
            path.push('/');
            path.push_str(match (&a, &b) {
                (Place::Segment(Segment::Static(a)), Place::Segment(Segment::Static(b))) => {
                    if a != b {
                        return None;
                    }
                    a
                }
                (Place::Segment(Segment::Static(text)), place) => {
                    other.accepts(place, text)?;
                    text
                }
                (place, Place::Segment(Segment::Static(text))) => {
                    self.accepts(place, text)?;
                    text
                }
                _ => "x",
            });
            // A glob takes all that follows, whatever the other route wants there.
            let (glob, taker, rest) = if a.is_rest() {
                (a, self, other)
            } else if b.is_rest() {
                (b, other, self)
            } else {
                continue;
            };
            let rest = rest.segments.get(n..).unwrap_or_default();
            for segment in rest.iter().skip(1) {
                path.push('/');
                path.push_str(match segment {
                    Segment::Static(text) => text,
                    Segment::Param(_) | Segment::Glob(_) => "x",
                });
            }
            let texts: Option<Vec<&str>> = rest
                .iter()
                .map(|segment| match segment {
                    Segment::Static(text) => Some(text.as_str()),
                    Segment::Param(_) | Segment::Glob(_) => None,
                })
                .collect();
            if let (Place::Segment(Segment::Glob(name)), Some(texts)) = (glob, texts)
                && !texts.is_empty()
                && !taker.admits(name, &texts.join("/"))
            {
                return None;
            }
            break;
        }
        Some(if path.is_empty() {
            "/".to_string()
        } else {
            path
        })
    }

    fn accepts(&self, place: &Place<'_>, text: &str) -> Option<()> {
        match place {
            Place::Segment(Segment::Param(name)) => self.admits(name, text).then_some(()),
            _ => Some(()),
        }
    }

    /// Which of two routes that match one request the router takes: the lesser.
    pub(super) fn specificity(&self, other: &Self) -> Ordering {
        for n in 0.. {
            let (a, b) = (self.place(n), other.place(n));
            let order = a.rank().cmp(&b.rank());
            if order != Ordering::Equal {
                return order;
            }
            if matches!(a, Place::End) || a.is_rest() {
                break;
            }
        }
        Ordering::Equal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::{RouteSet, Verbs};

    fn pair(a: &str, b: &str) -> Vec<Route> {
        let mut routes = RouteSet::new();
        routes.on(Verbs::GET, a, || async {});
        routes.on(Verbs::GET, b, || async {});
        routes.into_routes()
    }

    #[test]
    fn two_routes_meet_where_one_path_fits_both() {
        for (a, b, path) in [
            ("/{locale}/posts", "/posts/{id}", Some("/posts/posts")),
            ("/a/{x}", "/a/b", Some("/a/b")),
            ("/a/{*rest}", "/{x}/b/{y}", Some("/a/b/x")),
            ("/{*all}", "/a/b", Some("/a/b")),
            ("/a/{*rest}", "/a", None),
            ("/a/{x}", "/b/{x}", None),
            ("/a/{x}", "/a/{x}/b", None),
            ("/", "/{*all}", None),
        ] {
            let routes = pair(a, b);
            let (a, b) = (Shape::of(&routes[0]), Shape::of(&routes[1]));
            assert_eq!(a.meets(&b).as_deref(), path);
            assert_eq!(b.meets(&a).as_deref(), path);
        }
    }

    #[test]
    fn the_first_place_that_differs_decides() {
        for (first, second) in [
            ("/posts/{id}", "/{locale}/posts"),
            ("/a/b", "/a/{x}"),
            ("/a/{x}", "/a/{*rest}"),
            ("/a/{x}/c", "/{x}/b/c"),
        ] {
            let routes = pair(first, second);
            let (a, b) = (Shape::of(&routes[0]), Shape::of(&routes[1]));
            assert_eq!(a.specificity(&b), Ordering::Less, "{first} {second}");
            assert_eq!(b.specificity(&a), Ordering::Greater, "{first} {second}");
        }
    }
}
