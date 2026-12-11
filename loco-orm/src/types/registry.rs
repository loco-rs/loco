//! A named type registry (Rails `ActiveRecord::Type.register` / `lookup`, `AdapterSpecificRegistry`).
//!
//! A type is a Rust type implementing [`AttributeType`](super::AttributeType), fixed at compile
//! time; what Rails' registry adds is a *name* for one (`:foo`), constructed from arguments, with a
//! different one per adapter. [`TypeRegistry<T>`] keeps those names for any `T` the application
//! picks (an enum of its types, a boxed trait object): `register` adds a constructor under a
//! name, an adapter and an `override` flag, and `lookup` finds the one that applies to an adapter.
//!
//! Which registration wins is Rails' rule: an adapter-specific one beats a generic one, and an
//! `override` (the default) beats `override: false`; two that tie but for the adapter cannot both
//! apply, which is an error (Rails raises "Tried to register ... but ... conflicts").

use std::sync::Arc;

use crate::error::{Dialect, Error, Result};

/// The adapter name Rails gives a dialect (`:sqlite3`, `:postgresql`).
#[must_use]
pub const fn adapter_name(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Sqlite => "sqlite3",
        Dialect::Postgres => "postgresql",
    }
}

type Build<T> = Arc<dyn Fn(&[String]) -> T + Send + Sync>;

struct Registration<T> {
    name: String,
    adapter: Option<String>,
    overrides: bool,
    build: Build<T>,
}

impl<T> Registration<T> {
    /// Rails' `priority`: 1 for an adapter, 2 for an override (anything but `override: false`).
    fn priority(&self) -> u8 {
        u8::from(self.adapter.is_some()) | (u8::from(self.overrides) << 1)
    }

    fn matches(&self, name: &str, adapter: Option<&str>) -> bool {
        self.name == name && (self.adapter.is_none() || self.adapter.as_deref() == adapter)
    }

    /// Same priority but for the adapter bit, and only one of them names an adapter.
    fn conflicts_with(&self, other: &Self) -> bool {
        (self.priority() & !1) == (other.priority() & !1)
            && self.adapter.is_some() != other.adapter.is_some()
    }
}

/// A set of named, optionally adapter-specific, constructors of `T`.
pub struct TypeRegistry<T> {
    entries: Vec<Registration<T>>,
}

/// How a registration is made: `adapter:` and `override:`.
#[derive(Clone, Debug, Default)]
pub struct Options {
    adapter: Option<String>,
    overrides: Option<bool>,
}

impl Options {
    /// The registration applies to this adapter only (`adapter: :postgresql`).
    #[must_use]
    pub fn adapter(mut self, adapter: &str) -> Self {
        self.adapter = Some(adapter.to_owned());
        self
    }

    /// `override: false`: a more specific registration of the same name wins over this one.
    #[must_use]
    pub const fn no_override(mut self) -> Self {
        self.overrides = Some(false);
        self
    }
}

impl<T> Default for TypeRegistry<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<T> TypeRegistry<T> {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `register(name, ..)`: `build` makes the type from the lookup arguments.
    pub fn register(
        &mut self,
        name: &str,
        options: Options,
        build: impl Fn(&[String]) -> T + Send + Sync + 'static,
    ) {
        self.entries.push(Registration {
            name: name.to_owned(),
            adapter: options.adapter,
            overrides: options.overrides.unwrap_or(true),
            build: Arc::new(build),
        });
    }

    /// `lookup(name, *args, adapter:)`: the registration that applies, built with `args`. An
    /// error when none does, or when two apply and neither is the more specific.
    pub fn lookup(&self, name: &str, args: &[String], adapter: Option<&str>) -> Result<T> {
        let mut found: Option<&Registration<T>> = None;
        for candidate in self.entries.iter().filter(|r| r.matches(name, adapter)) {
            found = match found {
                None => Some(candidate),
                Some(best) => {
                    if best.conflicts_with(candidate) {
                        return Err(Error::Configuration(format!(
                            "Tried to register {name} for an adapter, but a generic registration of the same priority conflicts with it"
                        )));
                    }
                    if candidate.priority() >= best.priority() {
                        Some(candidate)
                    } else {
                        Some(best)
                    }
                }
            };
        }
        found
            .map(|r| (r.build)(args))
            .ok_or_else(|| Error::Configuration(format!("Unknown type {name:?}")))
    }

    /// [`lookup`](Self::lookup) for a connection's dialect (Rails' default `adapter:`).
    pub fn lookup_for(&self, dialect: Dialect, name: &str, args: &[String]) -> Result<T> {
        self.lookup(name, args, Some(adapter_name(dialect)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Made(&'static str, Vec<String>);

    #[test]
    fn adapter_specific_beats_generic_and_override_false_yields() {
        let mut r = TypeRegistry::new();
        r.register("foo", Options::default().no_override(), |a| {
            Made("generic", a.to_vec())
        });
        r.register("foo", Options::default().adapter("postgresql"), |a| {
            Made("pg", a.to_vec())
        });
        assert_eq!(r.lookup("foo", &[], Some("sqlite3")).unwrap().0, "generic");
        assert_eq!(r.lookup("foo", &[], Some("postgresql")).unwrap().0, "pg");
        assert!(r.lookup("bar", &[], None).is_err());
    }

    #[test]
    fn a_later_override_replaces_and_args_reach_the_constructor() {
        let mut r = TypeRegistry::new();
        r.register("foo", Options::default(), |a| Made("one", a.to_vec()));
        r.register("foo", Options::default(), |a| Made("two", a.to_vec()));
        assert_eq!(
            r.lookup("foo", &["arg".into()], None).unwrap(),
            Made("two", vec!["arg".into()])
        );
    }

    #[test]
    fn generic_and_adapter_specific_of_equal_rank_conflict() {
        let mut r = TypeRegistry::new();
        r.register("foo", Options::default(), |a| Made("generic", a.to_vec()));
        r.register("foo", Options::default().adapter("postgresql"), |a| {
            Made("pg", a.to_vec())
        });
        // both override (2 and 3): the same rank but for the adapter bit
        assert!(r.lookup("foo", &[], Some("postgresql")).is_err());
    }
}
