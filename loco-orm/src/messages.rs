//! Message text: `%{..}` interpolation, human names, and the typed message catalog (D221).
//!
//! Rails looks messages up in a runtime I18n backend keyed by strings
//! (`activerecord.errors.models.topic.attributes.title.taken`). Here the lookup is a value you
//! build: [`Messages`] holds overrides keyed by the typed [`ErrorKind`], the model type and the
//! typed column, and resolves them in Rails' order (attribute, model, record-wide, global, built-in
//! default). It is passed explicitly (`messages.translate::<M>(&errors)`), never a global.
//! Locale switching is `crate::locale`: [`Locales`](crate::locale::Locales) holds one `Messages` per tag.

use crate::error::{ErrorKind, ValidationErrors};
use crate::model::{Column, Model};

pub use crate::error::{humanize, interpolate};

impl<M: Model> HumanName for M {}

/// `Model.model_name.human` and `human_attribute_name`.
pub trait HumanName: Model {
    /// The model's name as a person reads it (`PriceEstimate` is `Price estimate`).
    #[must_use]
    fn human_name() -> String {
        humanize(Self::NAME)
    }
}

/// `column_for_attribute(..).human_name`.
pub trait HumanColumn: Column {
    /// The column's name as a person reads it (`author_name` is `Author name`).
    #[must_use]
    fn human_name(self) -> String {
        humanize(Self::NAME)
    }
}
impl<C: Column> HumanColumn for C {}

/// Overrides of the built-in messages and attribute names; see the module docs.
#[derive(Clone, Debug, Default)]
pub struct Messages {
    /// `errors.messages.<kind>`.
    global: Vec<(&'static str, String)>,
    /// `activerecord.errors.messages.<kind>`.
    record: Vec<(&'static str, String)>,
    /// `activerecord.errors.models.<model>.<kind>`.
    models: Vec<(&'static str, &'static str, String)>,
    /// `activerecord.errors.models.<model>.attributes.<attr>.<kind>`.
    attributes: Vec<(&'static str, &'static str, &'static str, String)>,
    /// `activerecord.attributes.<model>.<attr>`.
    names: Vec<(&'static str, String, String)>,
    /// `activerecord.models.<model>`: the name `Model.model_name.human` gives.
    model_names: Vec<(&'static str, String)>,
    /// `lookup_ancestors`: a single-table-inheritance model and the model it inherits from, asked
    /// about a name it has no entry for (`inherits`).
    ancestry: Vec<(&'static str, &'static str)>,
    /// `activerecord.errors.models.<owner>/<relation>.format`: how `full_messages_in` writes the
    /// errors of a relation's records (Rails `i18n_customize_full_message`).
    formats: Vec<(&'static str, &'static str, String)>,
    /// `activerecord.errors.messages.record_invalid` (Rails reads it before the global `errors.messages.record_invalid`).
    record_invalid: Option<String>,
    /// The catalogue of the parent locale (`en` for `en-US`), asked for a scope this one has no entry
    /// for before the next, wider scope is (D249).
    parent: Option<Box<Messages>>,
}

impl Messages {
    /// No overrides: the built-in messages.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `errors.messages.<kind>` (every model, after the record-wide scope).
    #[must_use]
    pub fn default_message(mut self, kind: &ErrorKind, text: impl Into<String>) -> Self {
        self.global.push((kind.code(), text.into()));
        self
    }

    /// `activerecord.errors.messages.<kind>`.
    #[must_use]
    pub fn message(mut self, kind: &ErrorKind, text: impl Into<String>) -> Self {
        self.record.push((kind.code(), text.into()));
        self
    }

    /// `activerecord.errors.models.<model>.<kind>`.
    #[must_use]
    pub fn model_message<M: Model>(mut self, kind: &ErrorKind, text: impl Into<String>) -> Self {
        self.models.push((M::NAME, kind.code(), text.into()));
        self
    }

    /// `activerecord.errors.models.<model>.attributes.<column>.<kind>`.
    #[must_use]
    pub fn attribute_message<C: Column>(
        mut self,
        _column: C,
        kind: &ErrorKind,
        text: impl Into<String>,
    ) -> Self {
        self.attributes
            .push((<C::Model as Model>::NAME, C::NAME, kind.code(), text.into()));
        self
    }

    /// The same, on a relation (`validates_associated :replies`).
    #[must_use]
    pub fn relation_message<R: crate::load::Relation>(
        mut self,
        _relation: R,
        kind: &ErrorKind,
        text: impl Into<String>,
    ) -> Self {
        self.attributes.push((
            <R::Source as Model>::NAME,
            R::NAME,
            kind.code(),
            text.into(),
        ));
        self
    }

    /// `activerecord.attributes.<model>.<column>`: the name messages and `full_messages` use.
    #[must_use]
    pub fn attribute_name<C: Column>(mut self, _column: C, name: impl Into<String>) -> Self {
        self.names
            .push((<C::Model as Model>::NAME, C::NAME.to_owned(), name.into()));
        self
    }

    /// `activerecord.models.<model>`: the name [`human_model_name`](Self::human_model_name)
    /// gives.
    #[must_use]
    pub fn model_name<M: Model>(mut self, name: impl Into<String>) -> Self {
        self.model_names.push((M::NAME, name.into()));
        self
    }

    /// `Child < Parent` (`lookup_ancestors`): a name `Child` has no entry for is looked up under
    /// `Parent`, for attribute names and model names.
    #[must_use]
    pub fn inherits<Child: Model, Parent: Model>(mut self) -> Self {
        self.ancestry.push((Child::NAME, Parent::NAME));
        self
    }

    /// `Model.model_name.human`: the registered name for the model or the nearest model it
    /// inherits from, else the humanised model name.
    #[must_use]
    pub fn human_model_name<M: Model>(&self) -> String {
        self.lineage(M::NAME)
            .into_iter()
            .find_map(|model| {
                self.chain().find_map(|c| {
                    c.model_names
                        .iter()
                        .rev()
                        .find(|(m, _)| *m == model)
                        .map(|(_, n)| n.clone())
                })
            })
            .unwrap_or_else(|| humanize(M::NAME))
    }

    /// The model, then each model it inherits from.
    fn lineage(&self, model: &str) -> Vec<String> {
        let mut out = vec![model.to_owned()];
        while let Some(parent) = self
            .chain()
            .find_map(|c| {
                c.ancestry
                    .iter()
                    .find(|(m, _)| out.last().is_some_and(|last| last == m))
            })
            .map(|(_, p)| (*p).to_owned())
            .filter(|p| !out.contains(p))
        {
            out.push(parent);
        }
        out
    }

    /// `activerecord.attributes.<owner>.<relation>`: the name a message calls the relation
    /// (`Super reference can't be blank`, `Cannot delete record because dependent client companies
    /// exist`).
    #[must_use]
    pub fn relation_name<R: crate::load::Relation>(
        mut self,
        _relation: R,
        name: impl Into<String>,
    ) -> Self {
        self.names
            .push((<R::Source as Model>::NAME, R::NAME.to_owned(), name.into()));
        self
    }

    /// `activerecord.attributes.<owner>.<relation>.<column>`: the name `full_messages_in` calls a
    /// column of the relation's records (`reference.base`, named `""` in Rails' test).
    #[must_use]
    pub fn nested_attribute_name<R: crate::load::Relation>(
        mut self,
        _relation: R,
        column: &str,
        name: impl Into<String>,
    ) -> Self {
        self.names.push((
            <R::Source as Model>::NAME,
            format!("{}.{column}", R::NAME),
            name.into(),
        ));
        self
    }

    /// `activerecord.errors.models.<owner>/<relation>.format`: the format `full_messages_in` uses
    /// for the errors of the relation's records, with `%{attribute}` and `%{message}`.
    #[must_use]
    pub fn relation_format<R: crate::load::Relation>(
        mut self,
        _relation: R,
        format: impl Into<String>,
    ) -> Self {
        self.formats
            .push((<R::Source as Model>::NAME, R::NAME, format.into()));
        self
    }

    /// `activerecord.errors.messages.record_invalid` (Rails reads it before the global `errors.messages.record_invalid`).
    #[must_use]
    pub fn record_invalid(mut self, text: impl Into<String>) -> Self {
        self.record_invalid = Some(text.into());
        self
    }

    /// This catalogue, then its parent locale's, and so on up.
    fn chain(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |m| m.parent.as_deref())
    }

    /// The parent locale's catalogue is asked about a scope when this one has no entry for it
    /// (`I18n::Backend::Fallbacks`: each key is tried in every locale of the chain before the next
    /// key is).
    #[must_use]
    pub fn fallback(mut self, parent: Self) -> Self {
        self.parent = Some(Box::new(parent));
        self
    }

    fn pick<'a>(&'a self, model: &str, attribute: &str, code: &str) -> Option<&'a str> {
        let later =
            |entry: &'a (&'static str, String)| (entry.0 == code).then_some(entry.1.as_str());
        self.chain()
            .find_map(|m| {
                m.attributes
                    .iter()
                    .rev()
                    .find(|(mo, a, k, _)| *mo == model && *a == attribute && *k == code)
                    .map(|(_, _, _, t)| t.as_str())
            })
            .or_else(|| {
                self.chain().find_map(|m| {
                    m.models
                        .iter()
                        .rev()
                        .find(|(mo, k, _)| *mo == model && *k == code)
                        .map(|(_, _, t)| t.as_str())
                })
            })
            .or_else(|| {
                self.chain()
                    .find_map(|m| m.record.iter().rev().find_map(later))
            })
            .or_else(|| {
                self.chain()
                    .find_map(|m| m.global.iter().rev().find_map(later))
            })
    }

    /// The name a message calls an attribute: the override, else the humanised name.
    fn attribute_label(&self, model: &str, attribute: &str) -> String {
        self.registered_name(model, attribute)
            .unwrap_or_else(|| humanize(attribute))
    }

    /// The name registered for an attribute, if any (an empty name counts).
    fn registered_name(&self, model: &str, attribute: &str) -> Option<String> {
        self.lineage(model).into_iter().find_map(|model| {
            self.chain().find_map(|c| {
                c.names
                    .iter()
                    .rev()
                    .find(|(m, a, _)| *m == model && a == attribute)
                    .map(|(_, _, n)| n.clone())
            })
        })
    }

    /// `human_attribute_name`: the override, else the humanised column name.
    #[must_use]
    pub fn human_attribute_name<C: Column>(&self, _column: C) -> String {
        self.attribute_label(<C::Model as Model>::NAME, C::NAME)
    }

    /// Rails `errors.generate_message(:title, :taken, message: .., value: ..)`: `message` when
    /// given, else the attribute, model, record-wide and global overrides in that order, else the
    /// built-in text; `%{attribute}`, `%{count}` and `%{value}` interpolated.
    #[must_use]
    pub fn generate_message<C: Column>(
        &self,
        column: C,
        kind: &ErrorKind,
        message: Option<&str>,
        value: Option<&str>,
    ) -> String {
        let attribute = self.human_attribute_name(column);
        let built_in = kind.message();
        let text = message
            .or_else(|| self.pick(<C::Model as Model>::NAME, C::NAME, kind.code()))
            .unwrap_or(&built_in);
        interpolate(text, Some(&attribute), kind.count().as_deref(), value)
    }

    /// The errors of a write of `M` with their built-in messages replaced by the overrides.
    /// A message the rule gave itself (`message = ".."`) is kept.
    #[must_use]
    pub fn translate<M: Model>(&self, errors: &ValidationErrors) -> ValidationErrors {
        let mut out = ValidationErrors::new();
        for (at, (name, kind, message, explicit)) in errors.details_flagged().enumerate() {
            let value = errors.attempt_text(at);
            let text = self.rendered(M::NAME, name, kind, message, explicit, value.as_deref());
            out.push_entry(name.to_owned(), kind.clone(), text);
        }
        out
    }

    /// [`translate`](Self::translate) when the caller knows the refused values: `value_of(column)`
    /// is what `%{value}` reads as (Rails passes the record's attribute; a typed error does not carry it).
    #[must_use]
    pub fn translate_with_values<M: Model>(
        &self,
        errors: &ValidationErrors,
        value_of: impl Fn(&str) -> Option<String>,
    ) -> ValidationErrors {
        let mut out = ValidationErrors::new();
        for (name, kind, message, explicit) in errors.details_flagged() {
            let value = value_of(name);
            let text = self.rendered(M::NAME, name, kind, message, explicit, value.as_deref());
            out.push_entry(name.to_owned(), kind.clone(), text);
        }
        out
    }

    /// Rails `errors.full_messages` with the catalog's attribute names (`human_attribute_name`):
    /// `Headline can't be blank`. An error on `base` is the message alone.
    #[must_use]
    pub fn full_messages<M: Model>(&self, errors: &ValidationErrors) -> Vec<String> {
        errors
            .details()
            .map(|(name, _, message)| {
                if name == "base" {
                    message.to_owned()
                } else {
                    format!("{} {message}", self.attribute_label(M::NAME, name))
                }
            })
            .collect()
    }

    /// One entry's text under the overrides of `model`'s scope.
    fn rendered(
        &self,
        model: &str,
        column: &str,
        kind: &ErrorKind,
        message: &str,
        explicit: bool,
        value: Option<&str>,
    ) -> String {
        if explicit {
            return message.to_owned();
        }
        if let ErrorKind::Restricted { relation, many } = kind {
            // `%{record}` is the relation's name, lowercased (Rails `human_attribute_name(..).downcase`).
            let record = self.attribute_label(model, relation).to_lowercase();
            return match self.pick(model, column, kind.code()) {
                Some(text) => text.replace("%{record}", &record),
                None => ErrorKind::restricted_text(&record, *many),
            };
        }
        match self.pick(model, column, kind.code()) {
            Some(text) => interpolate(
                text,
                Some(&self.attribute_label(model, column)),
                kind.count().as_deref(),
                value,
            ),
            None => message.to_owned(),
        }
    }

    /// [`translate`](Self::translate) for the errors of a graph: an entry filed under
    /// `relation.column` or `relation[i].column` is looked up in the scope of the relation's
    /// target model (Rails: `activerecord.errors.models.<associated model>.blank`), every other
    /// entry in the scope of the owner `R::Source` (D249). The entry keeps its name, so
    /// `full_messages` still reads `Birds name cannot be blank`.
    #[must_use]
    pub fn translate_in<R: crate::load::Relation>(
        &self,
        _relation: R,
        errors: &ValidationErrors,
    ) -> ValidationErrors {
        let mut out = ValidationErrors::new();
        for (at, (name, kind, message, explicit)) in errors.details_flagged().enumerate() {
            let value = errors.attempt_text(at);
            let nested = name
                .strip_prefix(R::NAME)
                .and_then(|rest| rest.split_once('.'))
                .filter(|(index, _)| {
                    index.is_empty() || (index.starts_with('[') && index.ends_with(']'))
                })
                .map(|(_, column)| column);
            let (model, column) = match nested {
                Some(column) => (<R::Target as Model>::NAME, column),
                None => (<R::Source as Model>::NAME, name),
            };
            let text = self.rendered(model, column, kind, message, explicit, value.as_deref());
            out.push_entry(name.to_owned(), kind.clone(), text);
        }
        out
    }

    /// `full_messages` of the errors of a graph, with the names and formats registered for the
    /// relation (`relation_name`, `nested_attribute_name`, `relation_format`). An entry nothing is
    /// registered for reads as `ValidationErrors::full_messages` has it.
    #[must_use]
    pub fn full_messages_in<R: crate::load::Relation>(
        &self,
        _relation: R,
        errors: &ValidationErrors,
    ) -> Vec<String> {
        let defaults = errors.full_messages();
        let owner = <R::Source as Model>::NAME;
        errors
            .details()
            .zip(defaults)
            .map(|((name, _, message), default)| {
                let nested = name
                    .strip_prefix(R::NAME)
                    .and_then(|rest| rest.split_once('.'))
                    .filter(|(index, _)| {
                        index.is_empty() || (index.starts_with('[') && index.ends_with(']'))
                    })
                    .map(|(_, column)| column);
                let key = nested.map_or_else(|| name.to_owned(), |c| format!("{}.{c}", R::NAME));
                let format = nested.and_then(|_| {
                    self.chain().find_map(|m| {
                        m.formats
                            .iter()
                            .rev()
                            .find(|(o, r, _)| *o == owner && *r == R::NAME)
                            .map(|(_, _, f)| f.clone())
                    })
                });
                let label = self.registered_name(owner, &key);
                // An error on the owner's own base, a name nothing is registered for, and a nested
                // base nothing is registered for read as `full_messages` has them.
                if name == "base"
                    || (nested.is_none() && label.is_none())
                    || (nested == Some("base") && label.is_none() && format.is_none())
                {
                    return default;
                }
                let label = label.unwrap_or_else(|| humanize(&key.replace('.', "_")));
                format
                    .unwrap_or_else(|| "%{attribute} %{message}".to_owned())
                    .replace("%{attribute}", &label)
                    .replace("%{message}", message)
            })
            .collect()
    }

    /// [`record_invalid_message`](Self::record_invalid_message) with the catalog's attribute names
    /// and `%{errors}` filled in with the full messages (`errors.messages.record_invalid`).
    #[must_use]
    pub fn record_invalid_message_of<M: Model>(&self, errors: &ValidationErrors) -> String {
        let full = self.full_messages::<M>(errors).join(", ");
        match self.chain().find_map(|m| m.record_invalid.clone()) {
            Some(text) => text.replace("%{errors}", &full),
            None => format!("Validation failed: {full}"),
        }
    }

    /// Rails `RecordInvalid#message`: `Validation failed: ` and the full messages, or the
    /// `record_invalid` override (`errors.messages.record_invalid`).
    #[must_use]
    pub fn record_invalid_message(&self, errors: &ValidationErrors) -> String {
        self.chain()
            .find_map(|m| m.record_invalid.clone())
            .unwrap_or_else(|| errors.record_invalid_message())
    }
}
