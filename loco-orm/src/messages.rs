//! Message text: `%{..}` interpolation, human names, and the typed message catalog.
//!
//! Rails looks messages up in a runtime I18n backend keyed by strings
//! (`activerecord.errors.models.topic.attributes.title.taken`). Here the lookup is a value you
//! build: [`Messages`] holds overrides keyed by the typed [`ErrorKind`], the model type and the
//! typed column, and resolves them in Rails' order (attribute, model, record-wide, global, built-in
//! default). It is passed explicitly (`messages.translate::<M>(&errors)`), never a global.
//! Locale switching is `crate::locale`: [`Locales`](crate::locale::Locales) holds one `Messages` per tag.

use crate::error::{Error, ErrorKey as _, ErrorKind, Result, ValidationErrors};
use crate::model::{Column, Model};

pub use crate::error::{humanize, interpolate};

impl<M: Model> HumanName for M {}

/// `Model.model_name.human` and `human_attribute_name`.
pub trait HumanName: Model {
    /// The model's name as a person reads it (`PriceEstimate` is `Price estimate`).
    #[must_use]
    fn human_name() -> String {
        Self::__model_name().human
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

/// A nested path with one separator (`contacts/addresses.street` is `contacts.addresses.street`).
fn dotted(path: &str) -> String {
    path.replace('/', ".")
}

/// Rails' `attribute.remove(/\[\d+\]/)`.
fn without_indexes(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(at) = rest.find('[') {
        let (before, tail) = rest.split_at(at);
        out.push_str(before);
        let digits = tail[1..].bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && tail[1 + digits..].starts_with(']') {
            rest = &tail[digits + 2..];
        } else {
            out.push('[');
            rest = &tail[1..];
        }
    }
    out + rest
}

/// Overrides of the built-in messages and attribute names; see the module docs.
#[derive(Clone, Debug, Default)]
pub struct Messages {
    /// `errors.messages.<kind>`.
    global: Vec<(&'static str, String)>,
    /// `activerecord.errors.messages.<kind>`.
    record: Vec<(&'static str, String)>,
    /// `activerecord.errors.models.<model>.<kind>`.
    models: Vec<(&'static str, &'static str, String)>,
    /// `errors.attributes.<attr>.<kind>`: one column name on any model, after the record-wide scope.
    any_attributes: Vec<(&'static str, &'static str, String)>,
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
    /// `errors.format`: how `full_messages` joins the attribute and the message.
    format: Option<String>,
    /// `activerecord.errors.models.<model>.format` (read once `customize_full_message` is on).
    model_formats: Vec<(&'static str, String)>,
    /// `activerecord.errors.models.<model>.attributes.<attr>.format` (the same).
    attribute_formats: Vec<(&'static str, String, String)>,
    /// `activerecord.errors.models.<model>/<path>.format`: the format of the errors under a nested path.
    nested_formats: Vec<(&'static str, String, String)>,
    /// `ActiveModel::Error.i18n_customize_full_message`: read the model and attribute formats.
    customize: bool,
    /// `activerecord.models.<model>` as `{one:, other:}`.
    model_forms: Vec<(&'static str, String, String)>,
    /// `attributes.<attr>`: a name for every model, by the attribute's path (`addresses.street`).
    any_names: Vec<(String, String)>,
    /// The app's own texts, by key (`I18n.t`).
    texts: Vec<(String, String)>,
    /// The catalogue of the parent locale (`en` for `en-US`), asked for a scope this one has no entry
    /// for before the next, wider scope is.
    parent: Option<Box<Self>>,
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
        column: C,
        kind: &ErrorKind,
        text: impl Into<String>,
    ) -> Self {
        self.attributes.push((
            <C::Model as Model>::NAME,
            column.error_key(),
            kind.code(),
            text.into(),
        ));
        self
    }

    /// `errors.attributes.<column>.<kind>`: the column's name on every model, tried after
    /// `activerecord.errors.messages` and before `errors.messages`.
    #[must_use]
    pub fn global_attribute_message<C: Column>(
        mut self,
        column: C,
        kind: &ErrorKind,
        text: impl Into<String>,
    ) -> Self {
        self.any_attributes
            .push((column.error_key(), kind.code(), text.into()));
        self
    }

    /// `activerecord.errors.models.<model>.attributes.<path>.<kind>` for an attribute that is not a
    /// column: `"reports.name"` gives the text for the `name` of every record of `reports`
    /// (`reports[3].name`).
    #[must_use]
    pub fn attribute_message_at<M: Model>(
        mut self,
        path: &'static str,
        kind: &ErrorKind,
        text: impl Into<String>,
    ) -> Self {
        self.attributes
            .push((M::NAME, path, kind.code(), text.into()));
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
    pub fn attribute_name<C: Column>(mut self, column: C, name: impl Into<String>) -> Self {
        self.names.push((
            <C::Model as Model>::NAME,
            column.error_key().to_owned(),
            name.into(),
        ));
        self
    }

    /// `activerecord.attributes.<model>/<path>`: the name of an attribute that is not a column, by its
    /// path (`"addresses.street"`, `"contacts.addresses.street"`).
    #[must_use]
    pub fn attribute_name_at<M: Model>(mut self, path: &str, name: impl Into<String>) -> Self {
        self.names.push((M::NAME, path.to_owned(), name.into()));
        self
    }

    /// `attributes.<attr>`: the name of an attribute on every model that has none of its own for it.
    /// `path` is a column's name, or a path (`"addresses.street"`).
    #[must_use]
    pub fn global_attribute_name(mut self, path: &str, name: impl Into<String>) -> Self {
        self.any_names.push((dotted(path), name.into()));
        self
    }

    /// A text of the app's own under a key, for [`text_of`](Self::text_of).
    #[must_use]
    pub fn text(mut self, key: &str, text: impl Into<String>) -> Self {
        self.texts.push((key.to_owned(), text.into()));
        self
    }

    /// The text under `key` (Rails `I18n.t(key)`); `None` when there is none.
    #[must_use]
    pub fn text_of(&self, key: &str) -> Option<&str> {
        self.chain().find_map(|c| {
            let mut texts = c.texts.iter().rev();
            texts.find(|(k, _)| k == key).map(|(_, t)| t.as_str())
        })
    }

    /// `activerecord.models.<model>`: the name [`human_model_name`](Self::human_model_name)
    /// gives.
    #[must_use]
    pub fn model_name<M: Model>(mut self, name: impl Into<String>) -> Self {
        self.model_names.push((M::NAME, name.into()));
        self
    }

    /// `activerecord.models.<model>` with plural forms (`one:` and `other:`), for
    /// [`human_model_name_count`](Self::human_model_name_count).
    #[must_use]
    pub fn model_name_forms<M: Model>(
        mut self,
        one: impl Into<String>,
        other: impl Into<String>,
    ) -> Self {
        self.model_forms.push((M::NAME, one.into(), other.into()));
        self
    }

    /// `errors.format`: how `full_messages` writes an attribute and its message
    /// (`"%{attribute} %{message}"` unless set).
    #[must_use]
    pub fn format(mut self, text: impl Into<String>) -> Self {
        self.format = Some(text.into());
        self
    }

    /// `activerecord.errors.models.<model>.format`; read when
    /// [`customize_full_message`](Self::customize_full_message) is on.
    #[must_use]
    pub fn model_format<M: Model>(mut self, text: impl Into<String>) -> Self {
        self.model_formats.push((M::NAME, text.into()));
        self
    }

    /// `activerecord.errors.models.<model>.attributes.<attr>.format`; read when
    /// [`customize_full_message`](Self::customize_full_message) is on.
    #[must_use]
    pub fn attribute_format<C: Column>(mut self, column: C, text: impl Into<String>) -> Self {
        self.attribute_formats.push((
            <C::Model as Model>::NAME,
            column.error_key().to_owned(),
            text.into(),
        ));
        self
    }

    /// `activerecord.attributes.<model>/contacts/addresses.country`: the name of an attribute under a
    /// nested path, written `"contacts.addresses.country"`. The indexes of an error's name
    /// (`contacts[0].addresses[2].country`) are left out of the lookup once
    /// [`customize_full_message`](Self::customize_full_message) is on.
    #[must_use]
    pub fn path_name<M: Model>(mut self, path: &str, name: impl Into<String>) -> Self {
        self.names.push((M::NAME, dotted(path), name.into()));
        self
    }

    /// `activerecord.errors.models.<model>/contacts/addresses.attributes.street.format`: the format of an
    /// attribute under a nested path; read when [`customize_full_message`](Self::customize_full_message) is on.
    #[must_use]
    pub fn path_format<M: Model>(mut self, path: &str, text: impl Into<String>) -> Self {
        self.attribute_formats
            .push((M::NAME, dotted(path), text.into()));
        self
    }

    /// `activerecord.errors.models.<model>/contacts/addresses.format`: the format of every error under a
    /// nested path; read when [`customize_full_message`](Self::customize_full_message) is on.
    #[must_use]
    pub fn nested_format<M: Model>(mut self, path: &str, text: impl Into<String>) -> Self {
        self.nested_formats
            .push((M::NAME, dotted(path), text.into()));
        self
    }

    /// `ActiveModel::Error.i18n_customize_full_message = true`. Off, as in Rails' own default,
    /// `full_messages` reads `errors.format` only.
    #[must_use]
    pub const fn customize_full_message(mut self) -> Self {
        self.customize = true;
        self
    }

    /// Whether the formats of models and attributes are read
    /// ([`customize_full_message`](Self::customize_full_message)).
    #[must_use]
    pub const fn customizes_full_message(&self) -> bool {
        self.customize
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
        self.human_model_name_count::<M>(1)
    }

    /// `Model.model_name.human(count: n)`: the `one` form for 1, the `other` form otherwise, or
    /// the one name registered with `model_name`.
    #[must_use]
    pub fn human_model_name_count<M: Model>(&self, count: i64) -> String {
        self.registered_model_name::<M>(count)
            .unwrap_or_else(|| M::__model_name().human)
    }

    /// `Model.model_name.human(default: "..")`: the registered name, else `default`.
    #[must_use]
    pub fn human_model_name_or<M: Model>(&self, default: &str) -> String {
        self.registered_model_name::<M>(1)
            .unwrap_or_else(|| default.to_owned())
    }

    fn registered_model_name<M: Model>(&self, count: i64) -> Option<String> {
        self.lineage(M::NAME).into_iter().find_map(|model| {
            self.chain().find_map(|c| {
                let plain = c.model_names.iter().rev().find(|(m, _)| *m == model);
                let forms = c.model_forms.iter().rev().find(|(m, _, _)| *m == model);
                match (plain, forms) {
                    (_, Some((_, one, other))) => Some(if count == 1 {
                        one.clone()
                    } else {
                        other.clone()
                    }),
                    (Some((_, n)), None) => Some(n.clone()),
                    _ => None,
                }
            })
        })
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
        // Rails: for each of `lookup_ancestors`, the attribute's entry then the model's.
        self.lineage(model)
            .into_iter()
            .find_map(|model| {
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
            })
            .or_else(|| {
                self.chain()
                    .find_map(|m| m.record.iter().rev().find_map(later))
            })
            .or_else(|| {
                self.chain().find_map(|m| {
                    m.any_attributes
                        .iter()
                        .rev()
                        .find(|(a, k, _)| *a == attribute && *k == code)
                        .map(|(_, _, t)| t.as_str())
                })
            })
            .or_else(|| {
                self.chain()
                    .find_map(|m| m.global.iter().rev().find_map(later))
            })
    }

    /// The name a message calls an attribute: the override, else the humanised name (of the last
    /// part of a path, `street` of `addresses.street`).
    fn attribute_label(&self, model: &str, attribute: &str) -> String {
        self.registered_name(model, attribute).unwrap_or_else(|| {
            let path = attribute.trim_end_matches('.');
            match attribute.rsplit_once('.') {
                Some((_, last)) if !last.is_empty() => humanize(last),
                _ => humanize(&path.replace('.', "/")),
            }
        })
    }

    /// The name registered for an attribute, if any (an empty name counts): the model's and those it
    /// inherits from, then the names for every model, by the path and by its last part.
    fn registered_name(&self, model: &str, attribute: &str) -> Option<String> {
        let attribute = dotted(attribute);
        let path = attribute.trim_end_matches('.');
        let anywhere = |key: &str| {
            self.chain().find_map(|c| {
                let mut names = c.any_names.iter().rev();
                names.find(|(a, _)| a == key).map(|(_, n)| n.clone())
            })
        };
        self.lineage(model)
            .into_iter()
            .find_map(|model| {
                self.chain().find_map(|c| {
                    c.names
                        .iter()
                        .rev()
                        .find(|(m, a, _)| *m == model && a == path)
                        .map(|(_, _, n)| n.clone())
                })
            })
            .or_else(|| anywhere(path))
            .or_else(|| {
                // Rails then reads the path itself as a model's (`attributes.person/contacts.gender`).
                let (first, rest) = path.split_once('.')?;
                self.chain().find_map(|c| {
                    c.names
                        .iter()
                        .rev()
                        .find(|(m, a, _)| a == rest && crate::model::signed::underscore(m) == first)
                        .map(|(_, _, n)| n.clone())
                })
            })
            .or_else(|| anywhere(attribute.rsplit_once('.')?.1))
    }

    /// `human_attribute_name`: the override, else the humanised column name.
    #[must_use]
    pub fn human_attribute_name<C: Column>(&self, column: C) -> String {
        self.attribute_label(<C::Model as Model>::NAME, column.error_key())
    }

    /// `Model.human_attribute_name("author_name", default: "..")`: for a name that is not a typed
    /// column. The registered name, else `default`, else the humanised name.
    #[must_use]
    pub fn human_attribute<M: Model>(&self, name: &str, default: Option<&str>) -> String {
        self.registered_name(M::NAME, name)
            .or_else(|| default.map(str::to_owned))
            .unwrap_or_else(|| self.attribute_label(M::NAME, name))
    }

    /// The name registered for an attribute; [`Error::MissingTranslation`](crate::Error::MissingTranslation)
    /// when there is none (Rails `human_attribute_name("name", raise: true)`), for a test that every
    /// attribute shown to a user has one.
    ///
    /// # Errors
    ///
    /// `MissingTranslation` when no catalog of the chain names the attribute.
    pub fn try_human_attribute<M: Model>(&self, name: &str) -> Result<String> {
        self.registered_name(M::NAME, name)
            .ok_or_else(|| Error::MissingTranslation {
                key: format!(
                    "activerecord.attributes.{}.{name}",
                    crate::model::signed::underscore(M::NAME)
                ),
            })
    }

    /// Rails `errors.generate_message(:title, :taken, message: .., value: ..)`: `message` when
    /// given, else the attribute, model, record-wide and global overrides in that order, else the
    /// built-in text; `%{attribute}`, `%{count}` and `%{value}` interpolated.
    #[must_use]
    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "literal template text"
    )]
    pub fn generate_message<C: Column>(
        &self,
        column: C,
        kind: &ErrorKind,
        message: Option<&str>,
        value: Option<&str>,
    ) -> String {
        let attribute = match kind {
            ErrorKind::Confirmation { attribute } => attribute.clone(),
            _ => self.human_attribute_name(column),
        };
        let built_in = kind.message();
        let text = message
            .or_else(|| self.pick(<C::Model as Model>::NAME, column.error_key(), kind.code()))
            .unwrap_or(&built_in);
        let model = self.model_label(<C::Model as Model>::NAME);
        interpolate(text, Some(&attribute), kind.count().as_deref(), value)
            .replace("%{model}", &model)
    }

    /// The errors of a write of `M` with their built-in messages replaced by the overrides.
    /// A message the rule gave itself (`message = ".."`) is kept.
    #[must_use]
    pub fn translate<M: Model>(&self, errors: &ValidationErrors) -> ValidationErrors {
        let mut out = ValidationErrors::new();
        for (at, (name, kind)) in errors.kinds().enumerate() {
            let value = errors.attempt_text(at);
            let text = self.rendered(M::NAME, name, errors, at, value.as_deref());
            out.push_entry(name.to_owned(), kind.clone(), text);
        }
        out.take_marks_of(errors)
    }

    /// `Model.model_name.human` by the model's name, for `%{model}`.
    fn model_label(&self, model: &str) -> String {
        self.lineage(model)
            .into_iter()
            .find_map(|m| {
                self.chain().find_map(|c| {
                    c.model_forms
                        .iter()
                        .rev()
                        .find(|(mo, _, _)| *mo == m)
                        .map(|(_, one, _)| one.clone())
                        .or_else(|| {
                            c.model_names
                                .iter()
                                .rev()
                                .find(|(mo, _)| *mo == m)
                                .map(|(_, n)| n.clone())
                        })
                })
            })
            .unwrap_or_else(|| humanize(model))
    }

    /// [`translate`](Self::translate) when the caller knows the refused values: `value_of(column)`
    /// is what `%{value}` reads as, ahead of the value the rule recorded.
    #[must_use]
    pub fn translate_with_values<M: Model>(
        &self,
        errors: &ValidationErrors,
        value_of: impl Fn(&str) -> Option<String>,
    ) -> ValidationErrors {
        let mut out = ValidationErrors::new();
        for (at, (name, kind)) in errors.kinds().enumerate() {
            let value = value_of(name).or_else(|| errors.attempt_text(at));
            let text = self.rendered(M::NAME, name, errors, at, value.as_deref());
            out.push_entry(name.to_owned(), kind.clone(), text);
        }
        out.take_marks_of(errors)
    }

    /// Rails `errors.full_messages` under these overrides: `errors.format`, and, once
    /// [`customize_full_message`](Self::customize_full_message) is on, the format of the
    /// attribute and of the model (then of the models it inherits from). Pass the errors
    /// [`translate`](Self::translate) returned.
    #[must_use]
    pub fn full_messages<M: Model>(&self, errors: &ValidationErrors) -> Vec<String> {
        errors
            .details()
            .map(|(name, _, message)| self.joined(M::NAME, name, message))
            .collect()
    }

    /// Rails `errors.full_messages_for(:title)`.
    #[must_use]
    pub fn full_messages_for<M: Model, C: crate::error::ErrorKey>(
        &self,
        errors: &ValidationErrors,
        column: C,
    ) -> Vec<String> {
        let key = column.error_key();
        errors
            .details()
            .filter(|(name, _, _)| *name == key)
            .map(|(name, _, message)| self.joined(M::NAME, name, message))
            .collect()
    }

    /// Rails `errors.as_json(full_messages: true)`, the attributes named by these overrides.
    #[must_use]
    pub fn to_json_full<M: Model>(
        &self,
        errors: &ValidationErrors,
    ) -> serde_json::Map<String, serde_json::Value> {
        errors.listed(|e| self.joined(M::NAME, e.attribute(), &e.message()).into())
    }

    /// Rails `errors.full_message(:title, "can't be blank")`: a message as
    /// [`full_messages`](Self::full_messages) gives it.
    #[must_use]
    pub fn full_message<C: Column>(&self, column: C, message: &str) -> String {
        self.joined(<C::Model as Model>::NAME, column.error_key(), message)
    }

    /// [`full_message`](Self::full_message) for a name that is not a column of `M` (`"base"`), or a nested path
    /// (`"contacts[0].street"`).
    #[must_use]
    pub fn full_message_at<M: Model>(&self, name: &str, message: &str) -> String {
        self.joined(M::NAME, name, message)
    }

    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "literal template text"
    )]
    fn joined(&self, model: &str, name: &str, message: &str) -> String {
        if name == "base" {
            return message.to_owned();
        }
        let stripped;
        let name = if self.customize {
            stripped = without_indexes(name);
            stripped.as_str()
        } else {
            name
        };
        let attribute = self.registered_name(model, name).unwrap_or_else(|| {
            let path = name.strip_suffix(".base").unwrap_or(name);
            humanize(&path.replace('.', "_"))
        });
        let path = dotted(name);
        let format = self
            .customize
            .then(|| {
                self.lineage(model).into_iter().find_map(|m| {
                    self.chain()
                        .find_map(|c| {
                            c.attribute_formats
                                .iter()
                                .rev()
                                .find(|(mo, a, _)| *mo == m && *a == path)
                                .map(|(_, _, f)| f.clone())
                        })
                        .or_else(|| {
                            self.chain().find_map(|c| match path.rsplit_once('.') {
                                Some((scope, _)) => c
                                    .nested_formats
                                    .iter()
                                    .rev()
                                    .find(|(mo, p, _)| *mo == m && p == scope)
                                    .map(|(_, _, f)| f.clone()),
                                None => c
                                    .model_formats
                                    .iter()
                                    .rev()
                                    .find(|(mo, _)| *mo == m)
                                    .map(|(_, f)| f.clone()),
                            })
                        })
                })
            })
            .flatten()
            .or_else(|| self.chain().find_map(|c| c.format.clone()))
            .unwrap_or_else(|| "%{attribute} %{message}".to_owned());
        format
            .replace("%{attribute}", &attribute)
            .replace("%{message}", message)
    }

    /// The text of entry `at` under the overrides of `model`'s scope.
    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "literal template text"
    )]
    fn rendered(
        &self,
        model: &str,
        column: &str,
        errors: &ValidationErrors,
        at: usize,
        value: Option<&str>,
    ) -> String {
        let Some((_, kind, message, explicit)) = errors.details_flagged().nth(at) else {
            return String::new();
        };
        // A confirmation's message is about the attribute it confirms.
        let confirms = matches!(kind, ErrorKind::Confirmation { .. });
        let about = column
            .strip_suffix("_confirmation")
            .filter(|_| confirms)
            .unwrap_or(column);
        let fill = |text: &str| {
            let text = interpolate(
                text,
                Some(&self.attribute_label(model, about)),
                kind.count().as_deref(),
                value,
            )
            .replace("%{model}", &self.model_label(model));
            errors.fill_options(at, text)
        };
        if explicit {
            return fill(errors.template_at(at).unwrap_or(message));
        }
        let picked = self.pick(model, &without_indexes(column), errors.message_key(at));
        if let ErrorKind::Restricted { relation, many } = kind {
            // `%{record}` is the relation's name, lowercased (Rails `human_attribute_name(..).downcase`).
            let record = self.attribute_label(model, relation).to_lowercase();
            return match picked {
                Some(text) => text.replace("%{record}", &record),
                None => ErrorKind::restricted_text(&record, *many),
            };
        }
        match picked {
            Some(text) => fill(text),
            None if confirms => ErrorKind::Confirmation {
                attribute: self.attribute_label(model, about),
            }
            .message(),
            None => message.to_owned(),
        }
    }

    /// [`translate`](Self::translate) for the errors of a graph: an entry filed under
    /// `relation.column` or `relation[i].column` is looked up in the scope of the relation's
    /// target model (Rails: `activerecord.errors.models.<associated model>.blank`), every other
    /// entry in the scope of the owner `R::Source`. The entry keeps its name, so
    /// `full_messages` still reads `Birds name cannot be blank`.
    #[must_use]
    pub fn translate_in<R: crate::load::Relation>(
        &self,
        _relation: R,
        errors: &ValidationErrors,
    ) -> ValidationErrors {
        let mut out = ValidationErrors::new();
        for (at, (name, kind)) in errors.kinds().enumerate() {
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
            let text = self.rendered(model, column, errors, at, value.as_deref());
            out.push_entry(name.to_owned(), kind.clone(), text);
        }
        out.take_marks_of(errors)
    }

    /// `full_messages` of the errors of a graph, with the names and formats registered for the
    /// relation (`relation_name`, `nested_attribute_name`, `relation_format`). An entry nothing is
    /// registered for reads as `ValidationErrors::full_messages` has it.
    #[must_use]
    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "literal template text"
    )]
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
    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "literal template text"
    )]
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
    #[allow(
        clippy::literal_string_with_formatting_args,
        reason = "literal template text"
    )]
    pub fn record_invalid_message(&self, errors: &ValidationErrors) -> String {
        self.chain()
            .find_map(|m| m.record_invalid.clone())
            .map_or_else(
                || errors.record_invalid_message(),
                |text| text.replace("%{errors}", &errors.full_messages().join(", ")),
            )
    }
}
