//! The HTTP verbs a route answers, as a bit set.

use std::{fmt, ops::BitOr};

use axum::{http::Method, routing::MethodFilter};

/// The verbs a route answers: `GET`, `POST|PUT`, or every verb.
///
/// A `GET` route also answers `HEAD`, as in Rails and axum; [`Verbs::GET`]
/// still prints as `GET`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Verbs(u16);

const ORDER: [(Verbs, Method); 9] = [
    (Verbs::GET, Method::GET),
    (Verbs::HEAD, Method::HEAD),
    (Verbs::POST, Method::POST),
    (Verbs::PUT, Method::PUT),
    (Verbs::PATCH, Method::PATCH),
    (Verbs::DELETE, Method::DELETE),
    (Verbs::OPTIONS, Method::OPTIONS),
    (Verbs::TRACE, Method::TRACE),
    (Verbs::CONNECT, Method::CONNECT),
];

impl Verbs {
    /// No verb. A route with no verb is reported when the routes are checked.
    pub const NONE: Self = Self(0);
    /// `GET` (and, implicitly, `HEAD`).
    pub const GET: Self = Self(1);
    /// `HEAD`.
    pub const HEAD: Self = Self(1 << 1);
    /// `POST`.
    pub const POST: Self = Self(1 << 2);
    /// `PUT`.
    pub const PUT: Self = Self(1 << 3);
    /// `PATCH`.
    pub const PATCH: Self = Self(1 << 4);
    /// `DELETE`.
    pub const DELETE: Self = Self(1 << 5);
    /// `OPTIONS`.
    pub const OPTIONS: Self = Self(1 << 6);
    /// `TRACE`.
    pub const TRACE: Self = Self(1 << 7);
    /// `CONNECT`.
    pub const CONNECT: Self = Self(1 << 8);
    /// Every verb, including ones axum does not name (Rails' `via: :all`).
    pub const ANY: Self = Self(1 << 15);

    /// Whether no verb is set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether this answers every verb.
    #[must_use]
    pub const fn is_any(self) -> bool {
        self.0 & Self::ANY.0 != 0
    }

    /// Whether every verb in `other` is in `self`.
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.is_any() || (self.0 & other.0 == other.0)
    }

    /// Whether `self` and `other` share a verb. `GET` and `HEAD` overlap,
    /// since a `GET` route answers `HEAD`.
    #[must_use]
    pub const fn overlaps(self, other: Self) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        if self.is_any() || other.is_any() {
            return true;
        }
        let a = self.with_implied_head();
        let b = other.with_implied_head();
        a.0 & b.0 != 0
    }

    const fn with_implied_head(self) -> Self {
        if self.0 & Self::GET.0 != 0 {
            Self(self.0 | Self::HEAD.0)
        } else {
            self
        }
    }

    /// Whether `method` is answered by these verbs.
    #[must_use]
    pub fn allows(self, method: &Method) -> bool {
        if self.is_any() {
            return true;
        }
        let verbs = self.with_implied_head();
        ORDER
            .iter()
            .any(|(verb, m)| m == method && verbs.0 & verb.0 != 0)
    }

    /// The verbs, as methods, in the order Rails prints them. [`Verbs::ANY`]
    /// yields every named method.
    #[must_use]
    pub fn methods(self) -> Vec<Method> {
        ORDER
            .iter()
            .filter(|(verb, _)| self.is_any() || self.0 & verb.0 != 0)
            .map(|(_, method)| method.clone())
            .collect()
    }

    /// The axum filter for these verbs, or `None` for no verb or every verb
    /// (axum's `any`).
    pub(crate) fn filter(self) -> Option<MethodFilter> {
        if self.is_any() {
            return None;
        }
        let mut filter: Option<MethodFilter> = None;
        for (verb, _) in &ORDER {
            if self.0 & verb.0 == 0 {
                continue;
            }
            let one = filter_of(*verb);
            filter = Some(filter.map_or(one, |f| f.or(one)));
        }
        filter
    }
}

fn filter_of(verb: Verbs) -> MethodFilter {
    match verb {
        Verbs::HEAD => MethodFilter::HEAD,
        Verbs::POST => MethodFilter::POST,
        Verbs::PUT => MethodFilter::PUT,
        Verbs::PATCH => MethodFilter::PATCH,
        Verbs::DELETE => MethodFilter::DELETE,
        Verbs::OPTIONS => MethodFilter::OPTIONS,
        Verbs::TRACE => MethodFilter::TRACE,
        Verbs::CONNECT => MethodFilter::CONNECT,
        _ => MethodFilter::GET,
    }
}

impl BitOr for Verbs {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl From<Method> for Verbs {
    /// A method axum does not name gives [`Verbs::NONE`].
    fn from(method: Method) -> Self {
        Self::from(&method)
    }
}

impl From<&Method> for Verbs {
    fn from(method: &Method) -> Self {
        ORDER
            .iter()
            .find(|(_, m)| m == method)
            .map_or(Self::NONE, |(verb, _)| *verb)
    }
}

impl From<&[Method]> for Verbs {
    fn from(methods: &[Method]) -> Self {
        methods
            .iter()
            .fold(Self::NONE, |acc, m| acc | Self::from(m))
    }
}

impl<const N: usize> From<[Method; N]> for Verbs {
    fn from(methods: [Method; N]) -> Self {
        Self::from(&methods[..])
    }
}

impl<const N: usize> From<&[Method; N]> for Verbs {
    fn from(methods: &[Method; N]) -> Self {
        Self::from(&methods[..])
    }
}

impl fmt::Display for Verbs {
    /// `GET`, `GET|POST`, or `ANY`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_any() {
            return f.write_str("ANY");
        }
        let mut first = true;
        for (verb, method) in &ORDER {
            if self.0 & verb.0 != 0 {
                if !first {
                    f.write_str("|")?;
                }
                f.write_str(method.as_str())?;
                first = false;
            }
        }
        Ok(())
    }
}

impl fmt::Debug for Verbs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Verbs({self})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_in_rails_order() {
        assert_eq!((Verbs::POST | Verbs::GET).to_string(), "GET|POST");
        assert_eq!(Verbs::ANY.to_string(), "ANY");
        assert_eq!(Verbs::NONE.to_string(), "");
    }

    #[test]
    fn get_answers_head() {
        assert!(Verbs::GET.allows(&Method::HEAD));
        assert!(Verbs::GET.overlaps(Verbs::HEAD));
        assert!(!Verbs::POST.allows(&Method::HEAD));
        assert!(!Verbs::GET.overlaps(Verbs::POST));
        assert!(Verbs::ANY.overlaps(Verbs::DELETE));
    }

    #[test]
    fn builds_from_methods() {
        let verbs = Verbs::from([Method::GET, Method::POST]);
        assert_eq!(verbs, Verbs::GET | Verbs::POST);
        assert_eq!(verbs.methods(), vec![Method::GET, Method::POST]);
        let custom = Method::from_bytes(b"PURGE").unwrap();
        assert!(Verbs::from(custom).is_empty());
        assert!(Verbs::from(&[Method::PATCH][..]).contains(Verbs::PATCH));
    }

    #[test]
    fn filter_covers_each_verb() {
        assert!(Verbs::NONE.filter().is_none());
        assert!(Verbs::ANY.filter().is_none());
        assert!((Verbs::PUT | Verbs::PATCH).filter().is_some());
    }
}
