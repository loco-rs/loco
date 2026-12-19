//! Dirty tracking of a loaded record that is changed in place (Rails `changed?`, `changes`,
//! `attribute_was`), and attributes read by name (Rails `read_attribute("title")`,
//! `attribute_names`, `has_attribute?`).
//!
//! A record stays plain data. [`Tracked`] holds the record and a snapshot of its values taken
//! when it was wrapped; it derefs to the record (also mutably), so `tracked.name.push_str("x")`
//! changes it in place and [`Tracked::changed`] compares every attribute with the snapshot.
//! Values are compared as the binds the database would receive ([`Bind`]).

use std::ops::{Deref, DerefMut};

use crate::model::{Column, Model};
use crate::types::Bind;

/// The current value of every attribute of `record` by name: the columns in `COLUMNS` order,
/// then the `#[transient]` attributes.
fn values<M: Model>(record: &M) -> Vec<(&'static str, Bind)> {
    let mut out: Vec<(&'static str, Bind)> = M::COLUMNS
        .iter()
        .map(|c| c.name)
        .zip(record.__binds())
        .collect();
    out.extend(
        record
            .__transient_binds()
            .into_iter()
            .map(|(name, bind)| (name.strip_prefix('~').unwrap_or(name), bind)),
    );
    out
}

/// The attribute a name resolves to: an attribute itself or an `alias_attribute` name.
fn resolve<M: Model>(name: &str) -> Option<&'static str> {
    if let Some(a) = M::ATTRIBUTES.iter().find(|a| **a == name) {
        return Some(a);
    }
    M::ALIASES
        .iter()
        .find(|(alias, _)| *alias == name)
        .map(|(_, target)| *target)
}

/// Rails `read_attribute(name)`: the value of the attribute (or alias) called `name`; `None`
/// for a name the model does not have.
#[must_use]
pub fn read_attribute<M: Model>(record: &M, name: &str) -> Option<Bind> {
    let target = resolve::<M>(name)?;
    values(record)
        .into_iter()
        .find(|(n, _)| *n == target)
        .map(|(_, b)| b)
}

/// Rails `attribute_names` of a record, by name.
#[must_use]
pub fn attribute_names<M: Model>() -> Vec<&'static str> {
    M::ATTRIBUTES.to_vec()
}

/// A record and the values it had when it was wrapped.
pub struct Tracked<M: Model> {
    record: M,
    original_record: M,
    original: Vec<(&'static str, Bind)>,
}

impl<M: Model + Clone> Tracked<M> {
    /// Wrap `record`: its present values are the original ones.
    #[must_use]
    pub fn new(record: M) -> Self {
        let original = values(&record);
        Self {
            original_record: record.clone(),
            record,
            original,
        }
    }

    /// The record as it was when wrapped: `tracked.original().change().set(..).update().on(&db)` writes
    /// the in-place change (Rails `save`).
    #[must_use]
    pub const fn original(&self) -> &M {
        &self.original_record
    }

    /// The names of the attributes that differ from the original (Rails `changed`).
    #[must_use]
    pub(crate) fn changed_attributes(&self) -> Vec<&'static str> {
        values(&self.record)
            .into_iter()
            .zip(&self.original)
            .filter(|((_, now), (_, was))| now != was)
            .map(|((name, _), _)| name)
            .collect()
    }

    /// Rails `normalize_changed_in_place_attributes` (run before `validate`): every attribute that changed since it was
    /// loaded (an in-place edit of a JSON document, say) is normalized again with its `normalize` function.
    pub fn normalize_changed_in_place(&mut self) {
        let sets: Vec<(&'static str, Bind)> = self
            .changes()
            .into_iter()
            .map(|(name, _, now)| (name, M::__normalize(name, now)))
            .collect();
        if !sets.is_empty() {
            self.record = self.record.__with_binds(&sets);
        }
    }

    /// Rails `changed?`.
    #[must_use]
    pub fn changed(&self) -> bool {
        !self.changed_attributes().is_empty()
    }

    /// Rails `title_changed?` for the column `C`.
    #[must_use]
    pub fn attribute_changed<C: Column<Model = M>>(&self, _column: C) -> bool {
        self.changed_attributes()
            .contains(&C::NAME.strip_prefix('~').unwrap_or(C::NAME))
    }

    /// Rails `changes`: `(name, was, now)` of every changed attribute.
    #[must_use]
    pub fn changes(&self) -> Vec<(&'static str, Bind, Bind)> {
        values(&self.record)
            .into_iter()
            .zip(&self.original)
            .filter(|((_, now), (_, was))| now != was)
            .map(|((name, now), (_, was))| (name, was.clone(), now))
            .collect()
    }

    /// Rails `attribute_was("name")`: the original value.
    #[must_use]
    pub fn attribute_was(&self, name: &str) -> Option<Bind> {
        let target = resolve::<M>(name)?;
        self.original
            .iter()
            .find(|(n, _)| *n == target)
            .map(|(_, b)| b.clone())
    }

    /// The record, dropping the snapshot.
    #[must_use]
    pub fn into_record(self) -> M {
        self.record
    }

    /// Rails `changes_applied`: the current values become the original ones.
    pub(crate) fn changes_applied(&mut self) {
        self.original = values(&self.record);
        self.original_record = self.record.clone();
    }
}

impl<M: Model + Clone> Deref for Tracked<M> {
    type Target = M;
    fn deref(&self) -> &M {
        &self.record
    }
}

impl<M: Model + Clone> DerefMut for Tracked<M> {
    fn deref_mut(&mut self) -> &mut M {
        &mut self.record
    }
}

/// What an attribute method answers: the attribute's name and the call's arguments.
pub type AttributeHandler =
    std::sync::Arc<dyn Fn(&str, &[serde_json::Value]) -> serde_json::Value + Send + Sync>;

/// Attribute methods called by name (Rails `attribute_method_prefix`, `attribute_method_suffix`,
/// `attribute_method_affix`, `respond_to?`, `public_send`). A declared affix makes `prefix + attribute +
/// suffix` a method for every attribute of `M`; without one, only the attribute itself
/// (`title`), its predicate (`title?`) and its writer (`title=`) exist.
pub struct AttributeMethods<M: Model> {
    affixes: Vec<(String, String, AttributeHandler)>,
    _model: std::marker::PhantomData<fn() -> M>,
}

impl<M: Model> Default for AttributeMethods<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M: Model> AttributeMethods<M> {
    /// No declared affixes.
    #[must_use]
    pub fn new() -> Self {
        Self {
            affixes: Vec::new(),
            _model: std::marker::PhantomData,
        }
    }

    /// `attribute_method_prefix prefix`.
    #[must_use]
    pub fn prefix(self, prefix: &str, handler: AttributeHandler) -> Self {
        self.affix(prefix, "", handler)
    }

    /// `attribute_method_suffix suffix`.
    #[must_use]
    pub fn suffix(self, suffix: &str, handler: AttributeHandler) -> Self {
        self.affix("", suffix, handler)
    }

    /// `attribute_method_affix prefix:, suffix:`.
    #[must_use]
    pub fn affix(mut self, prefix: &str, suffix: &str, handler: AttributeHandler) -> Self {
        self.affixes
            .push((prefix.to_owned(), suffix.to_owned(), handler));
        self
    }

    fn matched(&self, name: &str) -> Option<(&'static str, &AttributeHandler)> {
        self.affixes.iter().find_map(|(p, s, h)| {
            let inner = name.strip_prefix(p.as_str())?.strip_suffix(s.as_str())?;
            resolve::<M>(inner).map(|a| (a, h))
        })
    }

    /// Rails `respond_to?(name)` for the attribute methods.
    #[must_use]
    pub fn responds_to(&self, name: &str) -> bool {
        if name == "attribute_names" || (name == "id" && M::SINGLE_KEY.is_some()) {
            return true;
        }
        let bare = name.strip_suffix(['?', '=']).unwrap_or(name);
        resolve::<M>(bare).is_some() || self.matched(name).is_some()
    }

    /// Rails `public_send(name, *args)`: the declared affix's handler, or the attribute read.
    ///
    /// # Errors
    /// [`Error::NoMethod`](crate::error::Error::NoMethod) when `name` is no method of the model.
    pub fn call(
        &self,
        record: &M,
        name: &str,
        args: &[serde_json::Value],
    ) -> crate::error::Result<serde_json::Value> {
        if let Some((attribute, handler)) = self.matched(name) {
            return Ok(handler(attribute, args));
        }
        if let Some(Bind::Text(t)) = read_attribute(record, name) {
            return Ok(serde_json::Value::String(t));
        }
        Err(crate::error::Error::NoMethod {
            model: M::NAME,
            name: name.to_owned(),
        })
    }
}
