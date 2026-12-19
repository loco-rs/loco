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
    overrides: Option<bool>,
    build: Build<T>,
}

impl<T> Registration<T> {
    /// Rails' `priority`: 1 for an adapter, 2 unless `override: false`, 4 for an explicit
    /// `override: true`.
    fn priority(&self) -> u8 {
        u8::from(self.adapter.is_some())
            | (u8::from(self.overrides != Some(false)) << 1)
            | (u8::from(self.overrides == Some(true)) << 2)
    }

    fn matches(&self, name: &str, adapter: Option<&str>) -> bool {
        self.name == name && (self.adapter.is_none() || self.adapter.as_deref() == adapter)
    }

    /// Same priority but for the adapter bit, and only one of them names an adapter.
    fn conflicts_with(&self, other: &Self) -> bool {
        (self.priority() & 0b110) == (other.priority() & 0b110)
            && self.adapter.is_some() != other.adapter.is_some()
    }
}

/// `add_modifier(options, wrap)`: a lookup that carries every `key: value` of `options` is the
/// plain lookup, minus those keywords, passed through `wrap` (Rails `DecorationRegistration`).
struct Modifier<T> {
    keys: Vec<(String, String)>,
    adapter: Option<String>,
    wrap: Arc<dyn Fn(T) -> T + Send + Sync>,
}

/// A set of named, optionally adapter-specific, constructors of `T`.
pub struct TypeRegistry<T> {
    entries: Vec<Registration<T>>,
    modifiers: Vec<Modifier<T>>,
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

    /// `override: true`: this registration wins over an adapter-specific one of the same name.
    #[must_use]
    pub const fn force_override(mut self) -> Self {
        self.overrides = Some(true);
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
            modifiers: Vec::new(),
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
            overrides: options.overrides,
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
            .ok_or_else(|| Error::Configuration(format!("Unknown type :{name}")))
    }

    /// `add_modifier({ key: value }, wrap, adapter:)`: lookups that carry these keywords build the
    /// type without them and pass it through `wrap`.
    pub fn add_modifier(
        &mut self,
        keys: &[(&str, &str)],
        options: Options,
        wrap: impl Fn(T) -> T + Send + Sync + 'static,
    ) {
        self.modifiers.push(Modifier {
            keys: keys
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            adapter: options.adapter,
            wrap: Arc::new(wrap),
        });
    }

    /// [`lookup`](Self::lookup) with keyword arguments: modifiers whose keywords are all present
    /// (and whose adapter applies) wrap the result, the first registered outermost; the keywords
    /// they consume are not passed on, the others reach the constructor as `key=value` after `args`.
    pub fn lookup_kw(
        &self,
        name: &str,
        args: &[String],
        kwargs: &[(&str, &str)],
        adapter: Option<&str>,
    ) -> Result<T> {
        let mut rest: Vec<(String, String)> = kwargs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        let mut applied: Vec<&Modifier<T>> = Vec::new();
        for m in &self.modifiers {
            let adapter_ok = m.adapter.is_none() || m.adapter.as_deref() == adapter;
            if adapter_ok && m.keys.iter().all(|k| rest.contains(k)) {
                rest.retain(|kv| !m.keys.contains(kv));
                applied.push(m);
            }
        }
        let mut full: Vec<String> = args.to_vec();
        full.extend(rest.iter().map(|(k, v)| format!("{k}={v}")));
        let mut found = self.lookup(name, &full, adapter)?;
        for m in applied.into_iter().rev() {
            found = (m.wrap)(found);
        }
        Ok(found)
    }

    /// [`lookup`](Self::lookup) for a connection's dialect (Rails' default `adapter:`).
    pub fn lookup_for(&self, dialect: Dialect, name: &str, args: &[String]) -> Result<T> {
        self.lookup(name, args, Some(adapter_name(dialect)))
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code: a failed unwrap is the failing test"
)]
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
