//! One validation failure as a value of its own (Rails `ActiveModel::Error`), and what to look for among them.

use std::fmt;

use serde_json::{Map, Value};

use super::validation::StrictError;
use super::{humanize, interpolate, ErrorKey, ErrorKind, ValidationErrors};

/// The options Rails takes for the rule itself: never part of `details`, and ignored by `added?` and `==`.
const RULE_OPTIONS: [&str; 7] = [
    "if",
    "unless",
    "on",
    "allow_nil",
    "allow_blank",
    "strict",
    "except_on",
];

/// Whether an option describes the failure, not the rule that filed it.
pub(super) fn describes(name: &str) -> bool {
    !RULE_OPTIONS.contains(&name)
}

/// What `%{attribute}` reads for a failure: its attribute, or the one a confirmation confirms.
pub(super) fn attribute_of(name: &str, kind: &ErrorKind) -> String {
    match kind {
        ErrorKind::Confirmation { attribute } => attribute.clone(),
        _ => humanize(name),
    }
}

/// The text an option gives for `%{name}`.
fn option_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Replace every `%{name}` the options have a value for.
pub(super) fn interpolate_options(text: &str, options: &Map<String, Value>) -> String {
    let mut out = text.to_owned();
    for (name, value) in options {
        if out.contains("%{") {
            out = out.replace(&format!("%{{{name}}}"), &option_text(value));
        }
    }
    out
}

/// A kind's `%{count}` as an option value: a number when it reads as one.
fn count_value(text: String) -> Value {
    if let Ok(n) = text.parse::<i64>() {
        return n.into();
    }
    match text
        .parse::<f64>()
        .ok()
        .and_then(serde_json::Number::from_f64)
    {
        Some(n) => Value::Number(n),
        None => Value::String(text),
    }
}

/// One validation failure: the attribute, the kind, and what else is known about it
/// (Rails `ActiveModel::Error`).
///
/// ```
/// use loco_orm::error::{ErrorKind, ValidationError, ValidationErrors};
///
/// let mut errors = ValidationErrors::new();
/// errors.push(
///     ValidationError::named("mineral", ErrorKind::Named("not_enough"))
///         .with_option("count", 2)
///         .with_message("needs %{count} more"),
/// );
/// assert_eq!(errors.full_messages(), ["Mineral needs 2 more"]);
/// ```
#[derive(Clone)]
pub struct ValidationError {
    pub(super) attribute: String,
    pub(super) kind: ErrorKind,
    /// The message the caller wrote, as written (`%{..}` not yet filled in).
    pub(super) template: Option<String>,
    /// The message as an error set holds it.
    pub(super) rendered: Option<String>,
    pub(super) options: Map<String, Value>,
    /// The refused value, when `details` shows it.
    pub(super) value: Option<Value>,
    /// The refused value, for `%{value}` only.
    pub(super) attempt: Option<Value>,
    pub(super) strict: bool,
    /// The error of the app's own a `strict` rule raises.
    pub(super) raise: Option<StrictError>,
    /// The key a message catalog is asked for instead of the kind's.
    pub(super) key: Option<&'static str>,
    /// The message is the one of the kind it had before [`of_kind`](Self::of_kind), not the caller's.
    pub(super) renamed: bool,
}

/// The refused value is not shown: nothing here says whether its model filters the attribute.
impl fmt::Debug for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let options: Vec<(&String, &Value)> = self
            .options
            .iter()
            .filter(|(name, _)| *name != "value")
            .collect();
        f.debug_struct("ValidationError")
            .field("attribute", &self.attribute)
            .field("kind", &self.kind)
            .field("template", &self.template)
            .field("options", &options)
            .field("strict", &self.strict)
            .finish_non_exhaustive()
    }
}

impl ValidationError {
    /// A failure of `kind` on a column (Rails `ActiveModel::Error.new(record, :title, :blank)`).
    /// `ErrorKind::default()` is `invalid`, the type Rails uses when none is given.
    pub fn new<C: ErrorKey>(column: C, kind: ErrorKind) -> Self {
        Self::named(column.error_key(), kind)
    }

    /// A failure filed under a name that is not a column (`"family_members.name"`, `"base"`).
    pub fn named(name: impl Into<String>, kind: ErrorKind) -> Self {
        Self {
            attribute: name.into(),
            kind,
            template: None,
            rendered: None,
            options: Map::new(),
            value: None,
            attempt: None,
            strict: false,
            raise: None,
            key: None,
            renamed: false,
        }
    }

    /// Add an option: shown in [`details`](Self::details), and filled in for `%{name}` in the message.
    /// The options of a rule (`if`, `unless`, `on`, `allow_nil`, `allow_blank`, `strict`) are kept but
    /// are not part of the details.
    #[must_use]
    pub fn with_option(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.rendered = None;
        self.options.insert(name.to_owned(), value.into());
        self
    }

    /// Use this text instead of the kind's own (Rails `message:`). `%{attribute}`, `%{count}`,
    /// `%{value}` and `%{<option>}` are filled in.
    #[must_use]
    pub fn with_message(mut self, text: impl Into<String>) -> Self {
        self.rendered = None;
        self.template = Some(text.into());
        self.renamed = false;
        self
    }

    /// The same failure on another column, its message unchanged
    /// (Rails `errors.import(error, attribute: :parent)`).
    #[must_use]
    pub fn on<C: ErrorKey>(self, column: C) -> Self {
        self.on_named(column.error_key())
    }

    /// [`on`](Self::on) for a name that is not a column.
    #[must_use]
    pub fn on_named(mut self, name: impl Into<String>) -> Self {
        self.rendered = Some(self.message());
        self.attribute = name.into();
        self
    }

    /// The same failure under another kind, its message unchanged
    /// (Rails `errors.import(error, type: :invalid)`).
    #[must_use]
    pub fn of_kind(mut self, kind: ErrorKind) -> Self {
        let text = self.message();
        // The old kind's count stays an option: the message still speaks of it.
        if let Some(count) = self.kind.count() {
            self.options
                .entry("count".to_owned())
                .or_insert_with(|| count_value(count));
        }
        self.renamed |= self.template.is_none();
        self.template = Some(text.clone());
        self.rendered = Some(text);
        self.kind = kind;
        self
    }

    /// The name the failure is filed under.
    #[must_use]
    pub fn attribute(&self) -> &str {
        &self.attribute
    }

    /// Why it failed (Rails `error.type`).
    #[must_use]
    pub const fn kind(&self) -> &ErrorKind {
        &self.kind
    }

    /// Everything known about the failure (Rails `error.options`): the options given, the kind's
    /// `count`, the refused `value`, and the `message` when the caller wrote one.
    #[must_use]
    pub fn options(&self) -> Map<String, Value> {
        let mut out = self.described();
        for (name, value) in &self.options {
            if !describes(name) {
                out.insert(name.clone(), value.clone());
            }
        }
        if self.kind != ErrorKind::Custom
            && !self.renamed
            && let Some(text) = &self.template
        {
            out.insert("message".to_owned(), text.clone().into());
        }
        out
    }

    /// The options that describe the failure: without the rule's own and without the message.
    fn described(&self) -> Map<String, Value> {
        let mut out = Map::new();
        if let Some(count) = self.kind.count() {
            out.insert("count".to_owned(), count_value(count));
        }
        if let ErrorKind::NotANumber { value } = &self.kind {
            out.insert("value".to_owned(), value.clone().into());
        }
        if let ErrorKind::Confirmation { attribute } = &self.kind {
            out.insert("attribute".to_owned(), attribute.clone().into());
        }
        if let Some(value) = &self.value {
            out.insert("value".to_owned(), value.clone());
        }
        for (name, value) in &self.options {
            if describes(name) {
                out.insert(name.clone(), value.clone());
            }
        }
        out
    }

    /// Rails `error.details`: `{"error": "too_long", "count": 25}`. The `error` of a message of the
    /// caller's own ([`ErrorKind::Custom`]) is its text.
    #[must_use]
    pub fn details(&self) -> Map<String, Value> {
        let error = match self.kind {
            ErrorKind::Custom => self.message(),
            _ => self.kind.code().to_owned(),
        };
        let mut out = Map::new();
        out.insert("error".to_owned(), error.into());
        out.extend(self.described());
        out
    }

    /// The message (Rails `error.message`), with the built-in English text of the kind when the caller
    /// wrote none. [`Messages`](crate::messages::Messages) gives it in the app's own words or language.
    #[must_use]
    pub fn message(&self) -> String {
        self.rendered
            .clone()
            .unwrap_or_else(|| self.message_as(&attribute_of(&self.attribute, &self.kind)))
    }

    /// The message with `label` for `%{attribute}`.
    pub(super) fn message_as(&self, label: &str) -> String {
        let built_in = self.kind.message();
        let text = self.template.as_deref().unwrap_or(&built_in);
        if !text.contains("%{") {
            return text.to_owned();
        }
        let value = self
            .value
            .as_ref()
            .or(self.attempt.as_ref())
            .map(option_text);
        let text = interpolate(
            text,
            Some(label),
            self.kind.count().as_deref(),
            value.as_deref(),
        );
        interpolate_options(&text, &self.options)
    }

    /// The message after the attribute's name (Rails `error.full_message`).
    #[must_use]
    pub fn full_message(&self) -> String {
        ValidationErrors::full_message_named(&self.attribute, &self.message())
    }

    /// Rails `error.match?(:mineral, :not_enough, count: 2)`: whether everything `filter` names is so.
    #[must_use]
    pub fn matches(&self, filter: &ErrorFilter) -> bool {
        if filter.name.as_deref().is_some_and(|n| n != self.attribute)
            || filter.code.is_some_and(|c| c != self.kind.code())
        {
            return false;
        }
        if filter.options.is_empty() {
            return true;
        }
        let options = self.options();
        filter
            .options
            .iter()
            .all(|(name, value)| options.get(name) == Some(value))
    }

    /// Rails `error.strict_match?`: the same attribute, kind and options, whatever the message and
    /// the options of the rule. A message of the caller's own is its own kind.
    pub(super) fn same_failure(&self, other: &Self) -> bool {
        self.attribute == other.attribute
            && self.kind == other.kind
            && self.described() == other.described()
            && (self.kind != ErrorKind::Custom || self.message() == other.message())
    }
}

/// Equal when the attribute, the kind, the message written by the caller and the options are
/// (without the options of the rule).
impl PartialEq for ValidationError {
    fn eq(&self, other: &Self) -> bool {
        self.same_failure(other)
            && (self.kind == ErrorKind::Custom || self.template == other.template)
    }
}

impl Eq for ValidationError {}

/// [`full_message`](ValidationError::full_message).
impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.full_message())
    }
}

/// What to look for among the failures (the arguments of Rails' `errors.where` and `error.match?`).
/// What is not named matches everything.
///
/// ```
/// use loco_orm::error::{ErrorFilter, ErrorKind, ValidationError};
///
/// let error = ValidationError::named("name", ErrorKind::TooLong { count: 25 });
/// assert!(error.matches(&ErrorFilter::named("name").code("too_long")));
/// assert!(!error.matches(&ErrorFilter::named("name").option("count", 24)));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErrorFilter {
    name: Option<String>,
    code: Option<&'static str>,
    options: Map<String, Value>,
}

impl ErrorFilter {
    /// The failures of a column.
    pub fn on<C: ErrorKey>(column: C) -> Self {
        Self::named(column.error_key())
    }

    /// The failures filed under a name that is not a column.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            ..Self::default()
        }
    }

    /// Only the failures with this [`ErrorKind::code`].
    #[must_use]
    pub const fn code(mut self, code: &'static str) -> Self {
        self.code = Some(code);
        self
    }

    /// Only the failures whose option `name` has this value (`count`, `value`, or one of the app's).
    #[must_use]
    pub fn option(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.options.insert(name.to_owned(), value.into());
        self
    }
}
