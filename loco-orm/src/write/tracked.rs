//! Dirty tracking of a loaded record that is changed in place (Rails `changed?`, `changes`,
//! `attribute_was`), and attributes read by name (Rails `read_attribute("title")`,
//! `attribute_names`, `has_attribute?`).
//!
//! A record stays plain data. [`Tracked`] holds the record and a snapshot of its values taken
//! when it was wrapped; it derefs to the record (also mutably), so `tracked.name.push_str("x")`
//! changes it in place and [`Tracked::changed`] compares every attribute with the snapshot.
//! Values are compared as the binds the database would receive ([`Bind`]), by the rules a changeset
//! uses. It is also the `ActiveModel::Dirty` of a model without a table: `changes_applied`,
//! `previous_changes` and `restore` work on the value alone.

use std::ops::{Deref, DerefMut};

use crate::expr::Assign;
use crate::model::{Column, Keyed, Model, Writable};
use crate::types::{Bind, SqlType};
use crate::write::build::SetKey;
use crate::write::dirty::{is_value, Change, Key};
use crate::write::OneRow;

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

/// An attribute's value as JSON.
pub(super) fn json(bind: Bind) -> serde_json::Value {
    use serde_json::Value;
    match bind {
        Bind::Null(_) => Value::Null,
        Bind::Bool(v) => v.into(),
        Bind::I16(v) => v.into(),
        Bind::I32(v) => v.into(),
        Bind::I64(v) => v.into(),
        Bind::F32(v) => v.into(),
        Bind::F64(v) => v.into(),
        Bind::Text(v) | Bind::Numeric(v) | Bind::Enum(_, v) => v.into(),
        Bind::Json(v) => v,
        Bind::Bytes(v) => v.into(),
        Bind::Timestamp(v) => serde_json::json!(v),
        Bind::NaiveDateTime(v) => serde_json::json!(v),
        Bind::Date(v) => serde_json::json!(v),
        Bind::Time(v) => serde_json::json!(v),
        Bind::Uuid(v) => serde_json::json!(v),
        Bind::Decimal(v) => v.to_string().into(),
        Bind::Array(_, v) | Bind::Row(v) => v.into_iter().map(json).collect(),
        other => format!("{other:?}").into(),
    }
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

/// A named value before and after a change.
type Pair = (&'static str, Bind, Bind);

/// The name of the attribute `C` reads: a `#[transient]` one is marked with `~`.
fn attribute_name<C: Column>() -> &'static str {
    C::NAME.strip_prefix('~').unwrap_or(C::NAME)
}

/// The typed values of `C` in a list of changes; `None` when it is not in the list.
fn typed_change<C: Column>(changes: &[Pair]) -> Change<C::Type> {
    change_of::<C>(changes).map(|(_, was, now)| (C::Type::from_bind(was), C::Type::from_bind(now)))
}

/// The change of `C` in a list of changes.
fn change_of<C: Column>(changes: &[Pair]) -> Option<&Pair> {
    changes
        .iter()
        .find(|(name, _, _)| *name == attribute_name::<C>())
}

/// A record and the values it had when it was wrapped (Rails `ActiveModel::Dirty`).
pub struct Tracked<M: Model> {
    record: M,
    original_record: M,
    original: Vec<(&'static str, Bind)>,
    /// The values as they were last loaded, assigned or normalized: one that differs was changed in place.
    assigned: Vec<(&'static str, Bind)>,
    /// What [`set`](Self::set) was given for an attribute, before its `normalize` function.
    given: Vec<(&'static str, Bind)>,
    /// The attributes [`will_change`](Self::will_change) marked.
    forced: Vec<&'static str>,
    /// What the last [`changes_applied`](Self::changes_applied) applied.
    previous: Vec<Pair>,
}

impl<M: Model + Clone> Tracked<M> {
    /// Wrap `record`: its present values are the original ones.
    #[must_use]
    pub fn new(record: M) -> Self {
        let original = values(&record);
        Self {
            original_record: record.clone(),
            record,
            assigned: original.clone(),
            given: Vec::new(),
            original,
            forced: Vec::new(),
            previous: Vec::new(),
        }
    }

    /// `record`, changed from what `original` was.
    #[cfg(feature = "msgpack")]
    pub(crate) fn changed_from(original: M, record: M) -> Self {
        let mut tracked = Self::new(original);
        tracked.assigned = values(&record);
        tracked.record = record;
        tracked
    }

    /// The record as it was when wrapped.
    #[must_use]
    pub const fn original(&self) -> &M {
        &self.original_record
    }

    /// Rails `changed`: the names of the attributes that differ from the original, in the model's order.
    #[must_use]
    pub fn changed_names(&self) -> Vec<&'static str> {
        self.changes().into_iter().map(|(name, ..)| name).collect()
    }

    /// Rails `changed_attributes`: the original value of every changed attribute.
    #[must_use]
    pub fn changed_attributes(&self) -> Vec<(&'static str, Bind)> {
        self.changes()
            .into_iter()
            .map(|(name, was, _)| (name, was))
            .collect()
    }

    /// Rails `title = value`: sets a column as a changeset does, through its `normalize` function.
    /// A field written directly (`tracked.title = ..`) is a change in place, normalized by
    /// [`validate`](Self::validate).
    pub fn set<K, V, W>(&mut self, key: K, value: V)
    where
        K: SetKey<M, V, W>,
    {
        let mut sets = if K::READS {
            values(&self.record)
        } else {
            Vec::new()
        };
        let held = sets.len();
        key.__put(value, &mut sets);
        self.assign(sets.split_off(held));
    }

    /// Rails `normalize_attribute(:title)`: normalizes the present value of a column.
    pub fn normalize_attribute<C: Column<Model = M>>(&mut self, _column: C) {
        let name = attribute_name::<C>();
        let sets = values(&self.record)
            .into_iter()
            .filter(|(n, _)| *n == name)
            .collect();
        self.assign(sets);
    }

    /// Rails `normalize_changed_in_place_attributes` (run before `validate`): every attribute that changed in place
    /// since it was loaded or assigned (an edit of a JSON document, say) is normalized again with its
    /// `normalize` function. A value that already went through it does not go through it twice.
    pub fn normalize_changed_in_place(&mut self) {
        let sets = values(&self.record)
            .into_iter()
            .zip(&self.assigned)
            .filter(|((name, now), (_, was))| {
                !super::same_value(crate::facts::facts::<M>(), name, now, was)
            })
            .map(|(value, _)| value)
            .collect();
        self.assign(sets);
    }

    /// Rails `valid?`: normalizes what changed in place, then runs the model's rules. A rule that
    /// needs the database, such as `uniqueness`, is left to the save.
    ///
    /// # Errors
    /// The errors the rules left.
    pub fn validate(&mut self) -> Result<(), crate::error::ValidationErrors> {
        self.normalize_changed_in_place();
        super::valid_record::<M>(&self.record)
    }

    /// Writes `sets` through their `normalize` functions; the results count as assigned.
    fn assign(&mut self, sets: Vec<(&'static str, Bind)>) {
        if sets.is_empty() {
            return;
        }
        let sets: Vec<(&'static str, Bind)> = sets
            .into_iter()
            .map(|(name, bind)| {
                self.given
                    .retain(|(n, _)| *n != name.strip_prefix('~').unwrap_or(name));
                if M::NORMALIZES {
                    let plain = name.strip_prefix('~').unwrap_or(name);
                    self.given.push((plain, bind.clone()));
                }
                let bind = M::__normalize(name, bind);
                (name.strip_prefix('~').unwrap_or(name), bind)
            })
            .collect();
        self.record = self.record.__with_binds(&sets);
        let names: Vec<&'static str> = sets.into_iter().map(|(name, _)| name).collect();
        self.settle_assigned(&names);
    }

    /// The present values of `names` count as assigned.
    fn settle_assigned(&mut self, names: &[&str]) {
        for (now, assigned) in values(&self.record).into_iter().zip(&mut self.assigned) {
            if names.contains(&now.0) {
                *assigned = now;
            }
        }
    }

    /// Rails `changed?`.
    #[must_use]
    pub fn changed(&self) -> bool {
        !self.changes().is_empty()
    }

    /// Rails `title_changed?` for the column `C`.
    #[must_use]
    pub fn attribute_changed<C: Column<Model = M>>(&self, _column: C) -> bool {
        self.changed_names().contains(&attribute_name::<C>())
    }

    /// Rails `title_changed?(from: value)`: the attribute changed and was `value` before.
    /// For both sides, ask this and [`attribute_changed_into`](Self::attribute_changed_into).
    #[must_use]
    pub fn attribute_changed_from<C, V, W>(&self, _column: C, value: V) -> bool
    where
        C: Column<Model = M>,
        V: Assign<C, W>,
    {
        let changes = self.changes();
        is_value::<C, V, W>(change_of::<C>(&changes).map(|(_, was, _)| was), value)
    }

    /// Rails `title_changed?(to: value)`: the attribute changed and became `value`.
    #[must_use]
    pub fn attribute_changed_into<C, V, W>(&self, _column: C, value: V) -> bool
    where
        C: Column<Model = M>,
        V: Assign<C, W>,
    {
        let changes = self.changes();
        is_value::<C, V, W>(change_of::<C>(&changes).map(|(.., now)| now), value)
    }

    /// Rails `title_change`: the original and the present value of a changed attribute, `None` for an unchanged one.
    #[must_use]
    pub fn attribute_change<C: Column<Model = M>>(&self, _column: C) -> Change<C::Type> {
        typed_change::<C>(&self.changes())
    }

    /// Rails `color_changed?` of a store accessor: the key `key` of a document column differs.
    #[must_use]
    pub fn attribute_changed_key<T: Default, V: PartialEq, A>(&self, key: Key<M, T, V, A>) -> bool {
        self.attribute_change_key(key).is_some()
    }

    /// Rails `color_change` of a store accessor: the key's value before and after, `None` when it is the same.
    #[must_use]
    pub fn attribute_change_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<(V, V)> {
        key.of_binds(&self.changes())
    }

    /// Rails `color_was` of a store accessor: the key's original value; `None` while its column is unchanged.
    #[must_use]
    pub fn attribute_was_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<V> {
        key.was_of_binds(&self.changes())
    }

    /// The key's values before and after the last [`changes_applied`](Self::changes_applied) (Rails
    /// `saved_change_to_color`).
    #[must_use]
    pub fn attribute_previous_change_key<T: Default, V: PartialEq, A>(
        &self,
        key: Key<M, T, V, A>,
    ) -> Option<(V, V)> {
        key.of_binds(&self.previous)
    }

    /// Rails `changes`: `(name, was, now)` of every changed attribute.
    #[must_use]
    pub fn changes(&self) -> Vec<(&'static str, Bind, Bind)> {
        values(&self.record)
            .into_iter()
            .zip(&self.original)
            .filter(|((name, now), (_, was))| {
                self.forced.contains(name)
                    || !super::same_value(crate::facts::facts::<M>(), name, now, was)
            })
            .map(|((name, now), (_, was))| (name, was.clone(), now))
            .collect()
    }

    /// Rails `previous_changes`: `(name, was, now)` of every attribute the last
    /// [`changes_applied`](Self::changes_applied) applied. Later changes leave it alone.
    #[must_use]
    pub fn previous_changes(&self) -> &[(&'static str, Bind, Bind)] {
        &self.previous
    }

    /// Rails `title_previously_changed?`.
    #[must_use]
    pub fn attribute_previously_changed<C: Column<Model = M>>(&self, _column: C) -> bool {
        self.previous
            .iter()
            .any(|(name, ..)| *name == attribute_name::<C>())
    }

    /// Rails `title_previously_changed?(from: value)`: the attribute changed in the last [`changes_applied`](Self::changes_applied) and was `value` before.
    /// For both sides, ask this and [`attribute_previously_changed_into`](Self::attribute_previously_changed_into).
    #[must_use]
    pub fn attribute_previously_changed_from<C, V, W>(&self, _column: C, value: V) -> bool
    where
        C: Column<Model = M>,
        V: Assign<C, W>,
    {
        let changes = &self.previous;
        is_value::<C, V, W>(change_of::<C>(changes).map(|(_, was, _)| was), value)
    }

    /// Rails `title_previously_changed?(to: value)`: the attribute changed in the last [`changes_applied`](Self::changes_applied) and became `value`.
    #[must_use]
    pub fn attribute_previously_changed_into<C, V, W>(&self, _column: C, value: V) -> bool
    where
        C: Column<Model = M>,
        V: Assign<C, W>,
    {
        let changes = &self.previous;
        is_value::<C, V, W>(change_of::<C>(changes).map(|(.., now)| now), value)
    }

    /// Rails `title_previous_change`: the values before and after the last
    /// [`changes_applied`](Self::changes_applied), `None` when it did not change the attribute.
    #[must_use]
    pub fn attribute_previous_change<C: Column<Model = M>>(&self, _column: C) -> Change<C::Type> {
        typed_change::<C>(&self.previous)
    }

    /// Rails `title_will_change!`: the attribute counts as changed whatever its value, until
    /// the changes are applied, cleared or restored.
    pub fn will_change<C: Column<Model = M>>(&mut self, _column: C) {
        self.forced.push(attribute_name::<C>());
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

    /// Rails `changes_applied`: the current values become the original ones, and what
    /// changed becomes [`previous_changes`](Self::previous_changes). A `save` of your own calls it.
    pub fn changes_applied(&mut self) {
        self.previous = self.changes();
        self.settle();
    }

    /// Rails `clear_changes_information`: the current values become the original ones, and the
    /// previous changes are forgotten.
    pub fn clear_changes(&mut self) {
        self.previous.clear();
        self.settle();
    }

    fn settle(&mut self) {
        self.forced.clear();
        self.given.clear();
        self.original = values(&self.record);
        self.assigned.clone_from(&self.original);
        self.original_record = self.record.clone();
    }

    /// Rails `restore_title!`: put the original value of the column back.
    pub fn restore<C: Column<Model = M>>(&mut self, _column: C) {
        let name = attribute_name::<C>();
        self.forced.retain(|forced| *forced != name);
        self.given.retain(|(given, _)| *given != name);
        if let Some(was) = self.original.iter().find(|(n, _)| *n == name) {
            self.record = self.record.__with_binds(std::slice::from_ref(was));
        }
        self.settle_assigned(&[name]);
    }

    /// Rails `restore_attributes`: put every original value back.
    pub fn restore_all(&mut self) {
        self.forced.clear();
        self.given.clear();
        self.record = self.original_record.clone();
        self.assigned.clone_from(&self.original);
    }
}

impl<M: Writable + Keyed + Clone> Tracked<M> {
    /// The changeset that writes what changed, in place or with [`set`](Self::set) (Rails `save`):
    ///
    /// ```rust,ignore (needs an app)
    /// let mut topic = Tracked::new(topic);
    /// topic.content.push_str("!");
    /// let topic = topic.change().update().on(&db).await?;
    /// ```
    ///
    /// It is a changeset like that of the record itself, over the values the record was wrapped with. Track
    /// the record it answers from then on.
    #[must_use]
    pub fn change(&self) -> M::Changes<OneRow> {
        // A `#[transient]` attribute is not written: the record of the changeset holds it, for the rules.
        let mut transient = values(&self.record);
        transient.retain(|(name, _)| crate::model::column_index(M::COLUMNS, name).is_none());
        let record = self.original_record.__with_binds(&transient);
        let assigned = |name: &str, now: &Bind| {
            let mut all = self.assigned.iter();
            all.any(|(n, bind)| *n == name && bind == now)
        };
        let mut sets = Vec::new();
        let mut forced = Vec::new();
        for (name, was, now) in self.changes() {
            if crate::model::column_index(M::COLUMNS, name).is_none() {
                continue;
            }
            if self.forced.contains(&name) {
                forced.push((name, was));
            }
            // The write normalizes: an assigned value goes back to what was given.
            let given = self.given.iter().find(|(n, _)| *n == name);
            let bind = match given {
                Some((_, given)) if assigned(name, &now) => given.clone(),
                _ => now,
            };
            sets.push((name, bind));
        }
        super::Changes::of_tracked(record, sets, forced).into()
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

/// A declared prefix, suffix and what answers for them.
type Affix = (String, String, AttributeHandler);

/// An attribute method name taken apart (Rails `AttributeMethodPattern::AttributeMethod`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributeMethodMatch {
    /// The attribute, `title` of `title_changed?`.
    pub attr_name: &'static str,
    /// The method that answers for every attribute, `attribute_changed?` of `title_changed?`.
    pub proxy_target: String,
}

/// Attribute methods called by name (Rails `attribute_method_prefix`, `attribute_method_suffix`,
/// `attribute_method_affix`, `respond_to?`, `public_send`). A declared affix makes `prefix + attribute +
/// suffix` a method for every attribute of `M`; without one, only the attribute itself
/// (`title`), its predicate (`title?`) and its writer (`title=`) exist.
pub struct AttributeMethods<M: Model> {
    affixes: Vec<Affix>,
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

    /// Rails `attribute_method_patterns`: the declared `(prefix, suffix)` pairs.
    #[must_use]
    pub fn patterns(&self) -> Vec<(&str, &str)> {
        self.affixes
            .iter()
            .map(|(prefix, suffix, _)| (prefix.as_str(), suffix.as_str()))
            .collect()
    }

    /// The attribute and the declared affix `name` is made of (what Rails hands to
    /// `attribute_missing`); `None` when no affix matches.
    #[must_use]
    pub fn match_name(&self, name: &str) -> Option<AttributeMethodMatch> {
        let (attr_name, (prefix, suffix, _)) = self.matched(name)?;
        Some(AttributeMethodMatch {
            attr_name,
            proxy_target: format!("{prefix}attribute{suffix}"),
        })
    }

    fn matched(&self, name: &str) -> Option<(&'static str, &Affix)> {
        self.affixes.iter().find_map(|affix| {
            let (prefix, suffix, _) = affix;
            let inner = name
                .strip_prefix(prefix.as_str())?
                .strip_suffix(suffix.as_str())?;
            resolve::<M>(inner).map(|attribute| (attribute, affix))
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
        if let Some((attribute, (_, _, handler))) = self.matched(name) {
            return Ok(handler(attribute, args));
        }
        if let Some(bind) = read_attribute(record, name) {
            return Ok(json(bind));
        }
        Err(crate::error::Error::NoMethod {
            model: M::NAME,
            name: name.to_owned(),
        })
    }
}
