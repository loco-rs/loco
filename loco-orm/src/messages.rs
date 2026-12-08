//! Message text: `%{..}` interpolation, human names, and the typed message catalog (D221).
//!
//! Rails looks messages up in a runtime I18n backend keyed by strings
//! (`activerecord.errors.models.topic.attributes.title.taken`). Here the lookup is a value you
//! build: [`Messages`] holds overrides keyed by the typed [`ErrorKind`], the model type and the
//! typed column, and resolves them in Rails' order (attribute, model, record-wide, global, built-in
//! default). It is passed explicitly (`messages.translate::<M>(&errors)`), never a global.
//! Locale switching is not built: one `Messages` is one locale.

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
    names: Vec<(&'static str, &'static str, String)>,
    /// `errors.messages.record_invalid`.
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
            .push((<C::Model as Model>::NAME, C::NAME, name.into()));
        self
    }

    /// `errors.messages.record_invalid`.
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
        self.chain()
            .find_map(|c| {
                c.names
                    .iter()
                    .rev()
                    .find(|(m, a, _)| *m == model && *a == attribute)
                    .map(|(_, _, n)| n.clone())
            })
            .unwrap_or_else(|| humanize(attribute))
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
        for (name, kind, message, explicit) in errors.details_flagged() {
            let text = match self.pick(M::NAME, name, kind.code()) {
                Some(text) if !explicit => interpolate(
                    text,
                    Some(&self.attribute_label(M::NAME, name)),
                    kind.count().as_deref(),
                    None,
                ),
                _ => message.to_owned(),
            };
            out.push_entry(name.to_owned(), kind.clone(), text);
        }
        out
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
        for (name, kind, message, explicit) in errors.details_flagged() {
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
            let text = match self.pick(model, column, kind.code()) {
                Some(text) if !explicit => interpolate(
                    text,
                    Some(&self.attribute_label(model, column)),
                    kind.count().as_deref(),
                    None,
                ),
                _ => message.to_owned(),
            };
            out.push_entry(name.to_owned(), kind.clone(), text);
        }
        out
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
