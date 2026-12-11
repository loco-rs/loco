//! Lookup tables from a column's SQL type (or any key) to a type (Rails `ActiveRecord::Type::TypeMap` and
//! `HashLookupTypeMap`). [`TypeMap`] matches the key against each registration, last registered first,
//! and falls back to its parent; [`HashLookupTypeMap`] looks an exact key up and hands the lookup arguments
//! (a limit, a scale) on to the registration. Both memoise a lookup until the next registration.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// What a registration matches (Rails' `key === lookup_key`: a string, a case-insensitive pattern, a
/// number, a range, or a predicate).
#[derive(Clone)]
pub enum Matcher {
    /// The lookup key equals this text.
    Exact(String),
    /// The lookup key contains this text, ignoring case (`/varchar/i`).
    Contains(String),
    /// The lookup key is this number.
    Int(i64),
    /// The lookup key is a number in this range.
    Range(std::ops::RangeInclusive<i64>),
    /// The predicate holds for the lookup key.
    Predicate(Arc<dyn Fn(&str) -> bool + Send + Sync>),
}

impl Matcher {
    fn matches(&self, key: &str) -> bool {
        match self {
            Self::Exact(text) => text == key,
            Self::Contains(text) => key.to_lowercase().contains(&text.to_lowercase()),
            Self::Int(n) => key.parse::<i64>().is_ok_and(|k| k == *n),
            Self::Range(r) => key.parse::<i64>().is_ok_and(|k| r.contains(&k)),
            Self::Predicate(f) => f(key),
        }
    }
}

type Build<T> = Arc<dyn Fn(&str) -> T + Send + Sync>;

enum Entry<T> {
    Build(Build<T>),
    /// `alias_type(key, target)`: look `target` (plus the lookup key's `(..)` metadata) up instead.
    Alias(String),
}

/// Registrations matched against a lookup key, with an optional parent.
pub struct TypeMap<T> {
    mapping: Vec<(Matcher, Entry<T>)>,
    parent: Option<Arc<TypeMap<T>>>,
    cache: Mutex<HashMap<String, T>>,
}

impl<T: Clone + Default> Default for TypeMap<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + Default> TypeMap<T> {
    /// An empty map.
    #[must_use]
    pub fn new() -> Self {
        Self {
            mapping: Vec::new(),
            parent: None,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// An empty map that asks `parent` for what it does not know.
    #[must_use]
    pub fn with_parent(parent: Arc<Self>) -> Self {
        Self {
            parent: Some(parent),
            ..Self::new()
        }
    }

    /// `register_type(key, value)`.
    pub fn register(&mut self, key: Matcher, value: T)
    where
        T: Send + Sync + 'static,
    {
        self.register_with(key, move |_| value.clone());
    }

    /// `register_type(key) { |sql_type| .. }`.
    pub fn register_with(
        &mut self,
        key: Matcher,
        build: impl Fn(&str) -> T + Send + Sync + 'static,
    ) {
        self.mapping.push((key, Entry::Build(Arc::new(build))));
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// `alias_type(key, target)`: a lookup that matches `key` is looked up as `target`, keeping the
    /// parenthesised metadata of the lookup key (`number(20)`'s `(20)`).
    pub fn alias(&mut self, key: Matcher, target: &str) {
        self.mapping.push((key, Entry::Alias(target.to_owned())));
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn perform(&self, key: &str) -> Option<T> {
        match self.mapping.iter().rev().find(|(m, _)| m.matches(key)) {
            Some((_, Entry::Build(build))) => Some(build(key)),
            Some((_, Entry::Alias(target))) => {
                let metadata = key
                    .find('(')
                    .and_then(|open| {
                        key.rfind(')')
                            .filter(|close| *close > open)
                            .map(|close| &key[open..=close])
                    })
                    .unwrap_or("");
                self.perform(&format!("{target}{metadata}"))
            }
            None => self.parent.as_ref().and_then(|p| p.perform(key)),
        }
    }

    /// `fetch(key) { default }`: the registration, memoised, else what `default` makes.
    pub fn fetch(&self, key: &str, default: impl FnOnce(&str) -> T) -> T {
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
        {
            return hit.clone();
        }
        let found = self.perform(key).unwrap_or_else(|| default(key));
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.to_owned(), found.clone());
        found
    }

    /// `lookup(key)`: the registration, else the default value of `T`.
    pub fn lookup(&self, key: &str) -> T {
        self.fetch(key, |_| T::default())
    }
}

/// An exact key, text or number.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// `"varchar"`.
    Text(String),
    /// `1`.
    Int(i64),
}

impl From<&str> for Key {
    fn from(s: &str) -> Self {
        Self::Text(s.to_owned())
    }
}

impl From<i64> for Key {
    fn from(n: i64) -> Self {
        Self::Int(n)
    }
}

type HashBuild<T> = Arc<dyn Fn(&Key, &[i64]) -> T + Send + Sync>;

enum HashEntry<T> {
    Build(HashBuild<T>),
    Alias(Key),
}

/// Registrations by exact key; a lookup carries extra arguments for the registration.
pub struct HashLookupTypeMap<T> {
    mapping: HashMap<Key, HashEntry<T>>,
    cache: Mutex<HashMap<(Key, Vec<i64>), T>>,
}

impl<T: Clone + Default> Default for HashLookupTypeMap<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone + Default> HashLookupTypeMap<T> {
    /// An empty map.
    #[must_use]
    pub fn new() -> Self {
        Self {
            mapping: HashMap::new(),
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// `register_type(key, value)`.
    pub fn register(&mut self, key: impl Into<Key>, value: T)
    where
        T: Send + Sync + 'static,
    {
        self.register_with(key, move |_, _| value.clone());
    }

    /// `register_type(key) { |key, *args| .. }`.
    pub fn register_with(
        &mut self,
        key: impl Into<Key>,
        build: impl Fn(&Key, &[i64]) -> T + Send + Sync + 'static,
    ) {
        self.mapping
            .insert(key.into(), HashEntry::Build(Arc::new(build)));
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// `alias_type(type, alias_type)`: looking up `key` is looking up `target` with the same arguments.
    pub fn alias(&mut self, key: impl Into<Key>, target: impl Into<Key>) {
        self.mapping
            .insert(key.into(), HashEntry::Alias(target.into()));
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// `clear`.
    pub fn clear(&mut self) {
        self.mapping.clear();
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// `key?`.
    #[must_use]
    pub fn contains_key(&self, key: &Key) -> bool {
        self.mapping.contains_key(key)
    }

    fn perform(&self, key: &Key, args: &[i64], default: impl FnOnce(&Key, &[i64]) -> T) -> T {
        match self.mapping.get(key) {
            Some(HashEntry::Build(build)) => build(key, args),
            Some(HashEntry::Alias(target)) => self.perform(&target.clone(), args, default),
            None => default(key, args),
        }
    }

    /// `fetch(key, *args) { default }`: memoised per key and arguments.
    pub fn fetch(
        &self,
        key: impl Into<Key>,
        args: &[i64],
        default: impl FnOnce(&Key, &[i64]) -> T,
    ) -> T {
        let key = key.into();
        let slot = (key.clone(), args.to_vec());
        if let Some(hit) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&slot)
        {
            return hit.clone();
        }
        let found = self.perform(&key, args, default);
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(slot, found.clone());
        found
    }

    /// `lookup(key, *args)`.
    pub fn lookup(&self, key: impl Into<Key>, args: &[i64]) -> T {
        self.fetch(key, args, |_, _| T::default())
    }
}
