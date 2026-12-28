//! The set of validation failures a record carries (Rails `ActiveModel::Errors`).

use std::borrow::Cow;
use std::fmt;

use serde_json::{Map, Value};

use super::entry::{attribute_of, describes, interpolate_options};
use super::{interpolate, ErrorFilter, ErrorKey, ErrorKind, Messages, ValidationError};

/// Makes the error a `strict = MyError` rule raises, of the full message.
pub(super) type StrictError = fn(String) -> std::sync::Arc<dyn std::error::Error + Send + Sync>;

/// What few entries have. Boxed in [`ValidationErrors`] so an error set without any of it stays one
/// pointer wide: `Error` carries a `ValidationErrors` inline.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) struct Extras {
    /// The entries a `strict` rule filed, by index, with the error of the app's own it raises.
    strict: Vec<(usize, Option<StrictError>)>,
    /// The key a message catalog is asked for instead of the entry's kind (Rails
    /// `message: :custom_error`), by index.
    keys: Vec<(usize, &'static str)>,
    /// The indices of the entries that keep the message of another kind.
    renamed: Vec<usize>,
    /// The options given with an entry, by index.
    options: Vec<(usize, Map<String, Value>)>,
    /// The caller's message before `%{..}` was filled in, by index.
    templates: Vec<(usize, String)>,
    /// The failures of the attached records themselves, by relation and place.
    children: Vec<(&'static str, usize, ValidationErrors)>,
    /// The new record a create refused.
    refused: Refused,
}

/// The model of a refused new record, and its values.
#[derive(Clone, Default)]
struct Refused(Option<(std::any::TypeId, RefusedValues)>);
type RefusedValues = Vec<(&'static str, crate::types::Bind)>;

/// Two sets of the same failures are equal whatever record they are about.
impl PartialEq for Refused {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for Refused {}

/// It may hold a password.
impl fmt::Debug for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("..")
    }
}

/// A failure: its name, its kind and its message. A column's name and the message of
/// most kinds are not copied.
type Entry = (Cow<'static, str>, ErrorKind, Cow<'static, str>);

/// Validation failures, one entry per column or, for a rule that is not about one
/// column, per name given to `add_base`.
#[derive(Clone, Default)]
pub struct ValidationErrors {
    pub(super) errors: Vec<Entry>,
    /// Indices of the entries whose message the rule or caller wrote (`message = ".."`, `add`):
    /// a message catalog leaves those alone.
    pub(super) explicit: Vec<usize>,
    /// The attempted value of some entries (Rails `errors.details[:email]` `value:`), by index.
    pub(super) values: Vec<(usize, serde_json::Value)>,
    /// The value of the attribute when the entry was recorded, for every rule (Rails
    /// `generate_message` always passes `value:`, so `%{value}` fills in a message whatever the kind),
    /// by index. `values` is the subset Rails prints in `errors.details`.
    pub(super) attempts: Vec<(usize, serde_json::Value)>,
    /// `strict` marks, options and message templates. Rails raises `StrictValidationFailed` on the
    /// first strict entry.
    pub(super) extras: Option<Box<Extras>>,
}

/// The attributes with their failures. The refused values are not shown: nothing here says whether
/// their model filters them.
impl fmt::Debug for ValidationErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ValidationErrors")
            .field("errors", &self.errors)
            .finish_non_exhaustive()
    }
}
/// The failures are compared, not the record they are about.
impl PartialEq for ValidationErrors {
    fn eq(&self, other: &Self) -> bool {
        fn marks(errors: &ValidationErrors) -> Option<&Extras> {
            let extras = errors.extras.as_deref();
            extras.filter(|extras| **extras != Extras::default())
        }
        self.errors == other.errors
            && self.explicit == other.explicit
            && self.values == other.values
            && self.attempts == other.attempts
            && marks(self) == marks(other)
    }
}
impl Eq for ValidationErrors {}

impl ValidationErrors {
    /// The new record a create refused, as Rails' `invalid.record` answers it: correct it and create it again.
    /// `None` when `M` is not its model, and for an update or a row of `create_all` or a graph.
    ///
    /// ```no_run
    /// # use loco_orm::prelude::*;
    /// # #[model]
    /// # pub struct Post { pub id: Id<Post>, #[validate(presence)] pub title: String }
    /// # fn main() {}
    /// # async fn f(db: &Db) -> loco_orm::Result<()> {
    /// let created = Post::new().set(Post::title, "").create().on(db).await;
    /// if let Err(Error::Validation(invalid)) = created
    ///     && let Some(post) = invalid.record::<Post>()
    /// {
    ///     post.set(Post::title, "Untitled").create().on(db).await?;
    /// }
    /// # Ok(()) }
    /// ```
    #[must_use]
    pub fn record<M: crate::model::Model>(&self) -> Option<crate::write::Build<M>> {
        let (model, values) = self.extras.as_deref()?.refused.0.as_ref()?;
        (*model == std::any::TypeId::of::<M>())
            .then(|| crate::write::Build::__start(values.clone()))
    }

    /// Hold the refused record for [`record`](Self::record).
    pub(crate) fn refuse(
        &mut self,
        model: std::any::TypeId,
        values: Vec<(&'static str, crate::types::Bind)>,
    ) {
        self.extras_mut().refused = Refused(Some((model, values)));
    }

    /// Rails `errors.attribute_names`: the attributes that have an error, each once, in the order they were first
    /// found.
    #[must_use]
    pub fn attribute_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for (name, _, _) in &self.errors {
            if !names.contains(&name.as_ref()) {
                names.push(name);
            }
        }
        names
    }

    fn extras_mut(&mut self) -> &mut Extras {
        self.extras.get_or_insert_with(Box::default)
    }

    /// Mark every entry added since the set held `from` entries as the failure of a `strict` rule.
    #[doc(hidden)]
    pub fn mark_strict(&mut self, from: usize, raise: Option<StrictError>) {
        let to = self.errors.len();
        if from < to {
            let entries = (from..to).map(|at| (at, raise));
            self.extras_mut().strict.extend(entries);
        }
    }

    /// Every entry added since the set held `from` entries asks a message catalog for `key`
    /// (Rails `message: :custom_error`).
    #[doc(hidden)]
    pub fn message_key_since(&mut self, from: usize, key: &'static str) {
        let to = self.errors.len();
        if from < to {
            let entries = (from..to).map(|at| (at, key));
            self.extras_mut().keys.extend(entries);
        }
    }

    /// Give every entry added since the set held `from` entries options its message may read
    /// (`%{extra}`).
    #[doc(hidden)]
    pub fn options_since(&mut self, from: usize, options: &[(&'static str, String)]) {
        for at in from..self.errors.len() {
            let given: Map<String, Value> = options
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone().into()))
                .collect();
            if self.explicit.contains(&at) {
                self.keep_template(at);
                let text = &mut self.errors[at].2;
                *text = interpolate_options(text, &given).into();
            }
            let all = &mut self.extras_mut().options;
            match all.iter_mut().find(|(i, _)| *i == at) {
                Some((_, own)) => own.extend(given),
                None => all.push((at, given)),
            }
        }
    }

    /// Remember the message of entry `at` as written, before a `%{..}` in it is filled in.
    fn keep_template(&mut self, at: usize) {
        if self.errors[at].2.contains("%{") && self.template_at(at).is_none() {
            let text = self.errors[at].2.to_string();
            self.extras_mut().templates.push((at, text));
        }
    }

    /// The key entry `at` asks a catalog for: its rule's own, else its kind's.
    pub(crate) fn message_key(&self, at: usize) -> &'static str {
        self.key_at(at).unwrap_or_else(|| self.errors[at].1.code())
    }

    fn key_at(&self, at: usize) -> Option<&'static str> {
        let keys = &self.extras.as_deref()?.keys;
        keys.iter().find(|(i, _)| *i == at).map(|(_, key)| *key)
    }

    /// The full message of the first failure a `strict` rule filed: what Rails raises as
    /// `ActiveModel::StrictValidationFailed`. A write that meets one answers
    /// [`Error::StrictValidation`](crate::Error::StrictValidation).
    #[must_use]
    pub fn strict_failure(&self) -> Option<String> {
        self.first_strict().map(|(message, _)| message)
    }

    fn first_strict(&self) -> Option<(String, Option<StrictError>)> {
        let strict = &self.extras.as_deref()?.strict;
        let (at, raise) = *strict.iter().min_by_key(|(at, _)| *at)?;
        Some((self.full_messages().into_iter().nth(at)?, raise))
    }

    /// Give the entry just added the value that was refused (Rails `errors.add(.., value: v)`;
    /// `errors.details` shows it).
    pub fn with_last_value(&mut self, value: serde_json::Value) {
        if let Some(last) = self.errors.len().checked_sub(1) {
            if !self.attempts.iter().any(|(at, _)| *at == last) {
                self.attempts.push((last, value.clone()));
            }
            self.values.push((last, value));
        }
    }

    /// The refused value on every entry added since `from`: its `details` show it.
    #[doc(hidden)]
    pub fn valued_since(&mut self, from: usize, value: &serde_json::Value) {
        self.attempted_since(from, value);
        for at in from..self.errors.len() {
            self.values.push((at, value.clone()));
        }
    }

    /// The attribute's value for every entry added since `from` that has none yet: what
    /// `%{value}` reads in a message (it is not shown in `details`).
    #[doc(hidden)]
    pub fn attempted_since(&mut self, from: usize, value: &serde_json::Value) {
        for at in from..self.errors.len() {
            if !self.attempts.iter().any(|(i, _)| *i == at) {
                self.attempts.push((at, value.clone()));
            }
            // A message the rule wrote (`message: "%{value} is not a role"`) is interpolated, as Rails'
            // `generate_message` does with its `default:` text.
            if self.explicit.contains(&at) && self.errors[at].2.contains("%{") {
                let text = self.attempt_text(at);
                let count = self.errors[at].1.count();
                let attribute = attribute_of(&self.errors[at].0, &self.errors[at].1);
                self.keep_template(at);
                self.errors[at].2 = interpolate(
                    &self.errors[at].2,
                    Some(&attribute),
                    count.as_deref(),
                    text.as_deref(),
                )
                .into();
            }
        }
    }

    /// The text `%{value}` gives for entry `at` (`nil` is empty, a string is itself).
    pub(crate) fn attempt_text(&self, at: usize) -> Option<String> {
        self.attempts
            .iter()
            .find(|(i, _)| *i == at)
            .map(|(_, v)| match v {
                serde_json::Value::Null => String::new(),
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            })
    }

    /// Keep the entries `keep` says yes to, with `explicit`, `values` and `attempts` following
    /// their entries to their new places; the entries that went.
    fn retain_entries(&mut self, keep: impl Fn(&Entry) -> bool) -> Vec<Entry> {
        let mut map = Vec::new();
        let mut kept = 0;
        let mut errors = Vec::new();
        let mut gone = Vec::new();
        for entry in std::mem::take(&mut self.errors) {
            if keep(&entry) {
                map.push(Some(kept));
                errors.push(entry);
                kept += 1;
            } else {
                map.push(None);
                gone.push(entry);
            }
        }
        self.errors = errors;
        self.explicit = self
            .explicit
            .iter()
            .filter_map(|at| map.get(*at).copied().flatten())
            .collect();
        for list in [&mut self.values, &mut self.attempts] {
            *list = std::mem::take(list)
                .into_iter()
                .filter_map(|(at, v)| map.get(at).copied().flatten().map(|to| (to, v)))
                .collect();
        }
        if let Some(extras) = self.extras.as_deref_mut() {
            let to = |at: usize| map.get(at).copied().flatten();
            extras
                .strict
                .retain_mut(|(at, _)| to(*at).map(|n| *at = n).is_some());
            extras
                .keys
                .retain_mut(|(at, _)| to(*at).map(|n| *at = n).is_some());
            extras.renamed = extras.renamed.iter().filter_map(|at| to(*at)).collect();
            extras.options = std::mem::take(&mut extras.options)
                .into_iter()
                .filter_map(|(at, v)| to(at).map(|at| (at, v)))
                .collect();
            extras.templates = std::mem::take(&mut extras.templates)
                .into_iter()
                .filter_map(|(at, v)| to(at).map(|at| (at, v)))
                .collect();
        }
        self.drop_empty_extras();
        gone
    }

    /// No entry has extras any more: compare equal to a set that never had any.
    fn drop_empty_extras(&mut self) {
        let empty = |extras: &Extras| *extras == Extras::default() && extras.refused.0.is_none();
        if self.extras.as_deref().is_some_and(empty) {
            self.extras = None;
        }
    }

    /// [`details`](Self::details) with the refused value, where the rule recorded one (`uniqueness`
    /// does): Rails' `errors.details` entries `{error: :taken, value: "ann@example.com"}`.
    pub fn details_valued(
        &self,
    ) -> impl Iterator<Item = (&str, &ErrorKind, &str, Option<&serde_json::Value>)> {
        self.errors
            .iter()
            .enumerate()
            .map(|(i, (name, kind, message))| {
                let value = self.values.iter().find(|(at, _)| *at == i).map(|(_, v)| v);
                (name.as_ref(), kind, message.as_ref(), value)
            })
    }

    /// An empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a failure for a column: `errors.add(Review::rating, "must be 1 to 5")`.
    pub fn add<C: ErrorKey>(&mut self, column: C, message: impl Into<String>) {
        self.errors.push((
            column.error_key().into(),
            ErrorKind::Custom,
            message.into().into(),
        ));
        self.explicit.push(self.errors.len() - 1);
    }

    /// Record a typed failure for a column with the kind's default message
    /// (Rails `errors.add(:title, :blank)`). Answers the failure as it was filed.
    #[expect(
        clippy::missing_panics_doc,
        reason = "the failure at the last place was just filed"
    )]
    pub fn add_kind<C: ErrorKey>(&mut self, column: C, kind: ErrorKind) -> ValidationError {
        let message = kind.text();
        self.errors.push((column.error_key().into(), kind, message));
        let last = self.object(self.errors.len() - 1);
        last.expect("the failure just filed")
    }

    /// A typed failure under a name that is not a column (a relation, `errors.add(:developer, :required)`).
    pub fn add_kind_named(&mut self, name: &str, kind: ErrorKind) {
        let message = kind.text();
        self.errors.push((name.to_owned().into(), kind, message));
    }

    /// Record a typed failure for a column with a message of your own
    /// (Rails `errors.add(:title, :blank, message: "Empty")`).
    pub fn add_kind_with<C: ErrorKey>(&mut self, column: C, kind: ErrorKind, message: &str) {
        self.add_kind_with_named(column.error_key(), kind, message);
    }

    /// [`add_kind_with`](Self::add_kind_with) under a name that is not a column (`"base"`, a relation).
    pub fn add_kind_with_named(&mut self, key: &str, kind: ErrorKind, message: &str) {
        // `%{attribute}` and `%{count}` are filled in; `%{value}` only through
        // `Messages::generate_message`, which is given the value.
        let attribute = attribute_of(key, &kind);
        let text = interpolate(message, Some(&attribute), kind.count().as_deref(), None);
        self.errors.push((key.to_owned().into(), kind, text.into()));
        self.mark_last_explicit();
        // The attribute may read otherwise in a message catalog.
        #[allow(
            clippy::literal_string_with_formatting_args,
            reason = "Rails' placeholder"
        )]
        if message.contains("%{attribute}") {
            let at = self.errors.len() - 1;
            self.extras_mut().templates.push((at, message.to_owned()));
        }
    }

    /// The kinds recorded for a column: `errors.kinds_on(Topic::title)`
    /// (Rails `errors.where(:title).map(&:type)`).
    pub fn kinds_on<C: ErrorKey>(&self, column: C) -> impl Iterator<Item = &ErrorKind> {
        let key = column.error_key();
        self.errors
            .iter()
            .filter(move |(name, _, _)| name == key)
            .map(|(_, kind, _)| kind)
    }

    /// Rails' `errors.full_messages`: the column humanized, then the message
    /// (`"Author name can't be blank"`; `author_id` is `"Author has already been taken"`).
    #[must_use]
    pub fn full_messages(&self) -> Vec<String> {
        self.errors
            .iter()
            .map(|(field, _, message)| Self::full_message_named(field, message))
            .collect()
    }

    /// Rails `errors.full_message(:title, "can't be blank")`: a message as `full_messages` gives it.
    /// [`Messages::full_message`](crate::messages::Messages::full_message) uses the app's own names and format.
    #[must_use]
    pub fn full_message<C: ErrorKey>(column: C, message: &str) -> String {
        Self::full_message_named(column.error_key(), message)
    }

    /// [`full_message`](Self::full_message) for a name that is not a column (`"base"`).
    #[must_use]
    pub fn full_message_named(name: &str, message: &str) -> String {
        let mut full = String::with_capacity(name.len() + message.len() + 2);
        let _ = Self::write_full_message(&mut full, name, message);
        full
    }

    /// [`full_messages`](Self::full_messages) joined with `", "`.
    pub(super) fn write_full_messages(&self, out: &mut impl fmt::Write) -> fmt::Result {
        for (i, (field, _, message)) in self.errors.iter().enumerate() {
            if i > 0 {
                out.write_str(", ")?;
            }
            Self::write_full_message(out, field, message)?;
        }
        Ok(())
    }

    fn write_full_message(out: &mut impl fmt::Write, name: &str, message: &str) -> fmt::Result {
        // Rails `full_message`: an error on `:base` is the message alone.
        if name == "base" {
            return out.write_str(message);
        }
        // A child's error on its own base (`references[1].base`) names the association only
        // (`References[1] should be favorite`).
        let named = name.strip_suffix(".base").unwrap_or(name);
        // One lowercase word is only capitalized.
        if let Some(first) = named.chars().next()
            && named.bytes().all(|b| b.is_ascii_lowercase())
        {
            let rest = &named[1..];
            return write!(out, "{}{rest} {message}", first.to_ascii_uppercase());
        }
        let words = if named.contains('.') {
            super::humanize(&named.replace('.', "_"))
        } else {
            super::humanize(named)
        };
        write!(out, "{words} {message}")
    }

    /// File every failure of `inner` under `relation` (`ship.name`, or `birds[1].name` with an
    /// index), keeping its kind and message (Rails' `autosave` error merge).
    pub(crate) fn nest(&mut self, relation: &str, index: Option<usize>, inner: &Self) {
        for (name, kind, message) in &inner.errors {
            let key = match index {
                Some(i) => format!("{relation}[{i}].{name}"),
                None => format!("{relation}.{name}"),
            };
            let entry = (key.into(), kind.clone(), message.clone());
            if !self.errors.contains(&entry) {
                self.errors.push(entry);
            }
        }
    }

    /// Keep what the attached record at `index` of `relation` failed on.
    pub(crate) fn keep_child(&mut self, relation: &'static str, index: usize, own: Self) {
        self.extras_mut().children.push((relation, index, own));
    }

    pub(crate) fn child(&self, relation: &str, index: usize) -> Option<&Self> {
        let children = &self.extras.as_deref()?.children;
        let mut of = children.iter().filter(|c| c.0 == relation && c.1 == index);
        of.next().map(|(_, _, own)| own)
    }

    /// File one failure under a name.
    pub(crate) fn push_named(&mut self, name: &str, kind: ErrorKind) {
        let message = kind.text();
        self.errors.push((name.to_owned().into(), kind, message));
    }

    /// Every failure: name and kind.
    pub(crate) fn kinds(&self) -> impl Iterator<Item = (&str, &ErrorKind)> {
        self.errors
            .iter()
            .map(|(name, kind, _)| (name.as_ref(), kind))
    }

    /// Every failure: name, kind, message (Rails `errors.details` with the messages).
    pub fn details(&self) -> impl Iterator<Item = (&str, &ErrorKind, &str)> {
        self.errors
            .iter()
            .map(|(name, kind, message)| (name.as_ref(), kind, message.as_ref()))
    }

    /// Drop the failures of `kind` filed under `name`: a graph's child is not blank on the
    /// foreign key its owner is about to give it.
    pub(crate) fn forgive(&mut self, name: &str, kind: &ErrorKind) {
        self.retain_entries(|entry| !(entry.0 == name && &entry.1 == kind));
    }

    /// File a failure as is.
    pub fn push_entry(&mut self, name: String, kind: ErrorKind, message: String) {
        self.errors.push((name.into(), kind, message.into()));
    }

    /// The entry just filed carries a message the rule or caller wrote.
    pub fn mark_last_explicit(&mut self) {
        if let Some(last) = self.errors.len().checked_sub(1)
            && !self.explicit.contains(&last)
        {
            self.explicit.push(last);
        }
    }

    /// Rails `errors.delete(:title)`: remove every failure on `column`; the messages that went.
    pub fn delete<C: ErrorKey>(&mut self, column: C) -> Vec<String> {
        let key = column.error_key().to_owned();
        self.delete_where(|name, _| name == key)
    }

    /// Rails `errors.delete(:title, :blank)`: remove the failures on `column` of `kind`
    /// (`kind` as `added?` compares it, count included); the messages that went.
    pub fn delete_kind<C: ErrorKey>(&mut self, column: C, kind: &ErrorKind) -> Vec<String> {
        let key = column.error_key().to_owned();
        self.delete_where(|name, k| name == key && k == kind)
    }

    fn delete_where(&mut self, matches: impl Fn(&str, &ErrorKind) -> bool) -> Vec<String> {
        self.retain_entries(|entry| !matches(&entry.0, &entry.1))
            .into_iter()
            .map(|entry| entry.2.into_owned())
            .collect()
    }

    /// Rails `errors.full_messages_for(:title)`: the full messages of one column.
    #[must_use]
    pub fn full_messages_for<C: ErrorKey>(&self, column: C) -> Vec<String> {
        let key = column.error_key();
        let all = self.full_messages();
        self.errors
            .iter()
            .zip(all)
            .filter(|((name, _, _), _)| name == key)
            .map(|(_, full)| full)
            .collect()
    }

    /// Rails `errors.of_kind?(:title, :too_long)`: a failure of that type on `column`, whatever
    /// its options (`code` is `ErrorKind::code`).
    #[must_use]
    pub fn of_kind<C: ErrorKey>(&self, column: C, code: &str) -> bool {
        self.kinds_on(column).any(|k| k.code() == code)
    }

    /// Rails `errors.added?(:title, "custom text")`: a failure on `column` with exactly that
    /// message.
    #[must_use]
    pub fn added_message<C: ErrorKey>(&self, column: C, message: &str) -> bool {
        let key = column.error_key();
        self.errors
            .iter()
            .any(|(name, _, text)| name == key && text == message)
    }

    /// Rails `errors.import(error, attribute: :other)`: copy the failure `index` of `other` onto
    /// `column`, or onto its own column with `None`. `false` when `other` has no such failure.
    #[doc(hidden)]
    pub fn import(&mut self, other: &Self, index: usize, column: Option<&str>) -> bool {
        let Some(mut error) = other.object(index) else {
            return false;
        };
        if let Some(column) = column {
            error = error.on_named(column);
        }
        self.push(error);
        true
    }

    /// Rails `errors.merge!(other)`: import every failure of `other`.
    pub fn merge(&mut self, other: &Self) {
        for index in 0..other.errors.len() {
            self.import(other, index, None);
        }
    }

    /// Whether `column` has a failure of this kind (Rails `errors.added?(:col, :kind)`). One with options
    /// of its own is found by [`added`](Self::added).
    #[must_use]
    pub fn has_kind<C: ErrorKey>(&self, column: C, kind: &ErrorKind) -> bool {
        let key = column.error_key();
        self.errors
            .iter()
            .enumerate()
            .any(|(at, (name, k, _))| name == key && k == kind && !self.has_options(at))
    }

    /// The failures filed under exactly this name, kinds and messages.
    pub(crate) fn under(
        &self,
        name: impl Into<String>,
    ) -> impl Iterator<Item = (&ErrorKind, &str)> + '_ {
        let name: String = name.into();
        self.errors
            .iter()
            .filter(move |(n, _, _)| *n == name)
            .map(|(_, kind, message)| (kind, message.as_ref()))
    }

    /// Rails' `RecordInvalid#message`: `Validation failed: ` and the full messages, joined by `, `.
    #[must_use]
    pub fn record_invalid_message(&self) -> String {
        format!("Validation failed: {}", self.full_messages().join(", "))
    }

    /// Move another set's failures in, after these (Rails `errors.merge!`).
    pub fn append(&mut self, mut other: Self) {
        if self.is_empty()
            && self.explicit.is_empty()
            && self.values.is_empty()
            && self.attempts.is_empty()
            && self.extras.is_none()
        {
            *self = other;
            return;
        }
        let base = self.errors.len();
        self.explicit
            .extend(other.explicit.iter().map(|i| i + base));
        self.values
            .extend(other.values.iter().map(|(i, v)| (i + base, v.clone())));
        self.attempts
            .extend(other.attempts.iter().map(|(i, v)| (i + base, v.clone())));
        if let Some(extras) = other.extras.take() {
            let mine = self.extras_mut();
            mine.strict
                .extend(extras.strict.iter().map(|(i, raise)| (i + base, *raise)));
            mine.keys
                .extend(extras.keys.iter().map(|(i, key)| (i + base, *key)));
            mine.renamed.extend(extras.renamed.iter().map(|i| i + base));
            mine.options
                .extend(extras.options.into_iter().map(|(i, v)| (i + base, v)));
            mine.templates
                .extend(extras.templates.into_iter().map(|(i, v)| (i + base, v)));
        }
        self.errors.append(&mut other.errors);
    }

    /// The options given with entry `at`.
    fn options_at(&self, at: usize) -> Option<&Map<String, Value>> {
        let options = &self.extras.as_deref()?.options;
        options.iter().find(|(i, _)| *i == at).map(|(_, o)| o)
    }

    /// Whether entry `at` was given options that describe it.
    fn has_options(&self, at: usize) -> bool {
        self.options_at(at)
            .is_some_and(|options| options.keys().any(|name| describes(name)))
    }

    /// The caller's message of entry `at` as written, when `%{..}` was filled in.
    pub(crate) fn template_at(&self, at: usize) -> Option<&str> {
        let templates = &self.extras.as_deref()?.templates;
        templates
            .iter()
            .find(|(i, _)| *i == at)
            .map(|(_, t)| t.as_str())
    }

    /// Fill in the `%{..}` the options of entry `at` name.
    pub(crate) fn fill_options(&self, at: usize, text: String) -> String {
        match self.options_at(at) {
            Some(options) => interpolate_options(&text, options),
            None => text,
        }
    }

    /// The options, values and marks of `from`, whose entries these are under other messages.
    pub(crate) fn take_marks_of(mut self, from: &Self) -> Self {
        self.values.clone_from(&from.values);
        self.attempts.clone_from(&from.attempts);
        self.explicit.clone_from(&from.explicit);
        self.extras.clone_from(&from.extras);
        self
    }

    /// Add a failure (Rails `errors.add` with options, `errors.import`).
    pub fn push(&mut self, error: ValidationError) {
        let at = self.errors.len();
        let text = error.message();
        if error.template.is_some() || error.kind == ErrorKind::Custom {
            self.explicit.push(at);
        }
        if let Some(value) = error.value {
            self.values.push((at, value));
        }
        if let Some(value) = error.attempt {
            self.attempts.push((at, value));
        }
        if error.strict {
            self.extras_mut().strict.push((at, error.raise));
        }
        if let Some(key) = error.key {
            self.extras_mut().keys.push((at, key));
        }
        if error.renamed {
            self.extras_mut().renamed.push(at);
        }
        if !error.options.is_empty() {
            self.extras_mut().options.push((at, error.options));
        }
        if let Some(template) = error.template.filter(|t| *t != text) {
            self.extras_mut().templates.push((at, template));
        }
        self.errors
            .push((error.attribute.into(), error.kind, text.into()));
    }

    fn object(&self, at: usize) -> Option<ValidationError> {
        let (name, kind, message) = self.errors.get(at)?;
        let strict = self
            .extras
            .as_deref()
            .and_then(|e| e.strict.iter().find(|(i, _)| *i == at));
        let find = |list: &[(usize, Value)]| {
            list.iter()
                .find(|(i, _)| *i == at)
                .map(|(_, value)| value.clone())
        };
        Some(ValidationError {
            attribute: name.to_string(),
            kind: kind.clone(),
            template: self
                .explicit
                .contains(&at)
                .then(|| self.template_at(at).unwrap_or(message).to_owned()),
            rendered: Some(message.to_string()),
            options: self.options_at(at).cloned().unwrap_or_default(),
            value: find(&self.values),
            attempt: find(&self.attempts),
            strict: strict.is_some(),
            raise: strict.and_then(|(_, raise)| *raise),
            key: self.key_at(at),
            renamed: self
                .extras
                .as_deref()
                .is_some_and(|e| e.renamed.contains(&at)),
        })
    }

    /// The failures as values, in the order they were recorded (Rails `errors.objects`).
    pub fn objects(&self) -> impl Iterator<Item = ValidationError> + '_ {
        (0..self.errors.len()).filter_map(|at| self.object(at))
    }

    /// The first failure (Rails `errors.first`).
    #[must_use]
    pub fn first(&self) -> Option<ValidationError> {
        self.object(0)
    }

    /// The failures `filter` matches (Rails `errors.where(:name, :too_long, count: 25)`).
    #[must_use]
    pub fn matching(&self, filter: &ErrorFilter) -> Vec<ValidationError> {
        self.objects().filter(|e| e.matches(filter)).collect()
    }

    /// Remove the failures `filter` matches (Rails `errors.delete(:name, :too_long, count: 25)`);
    /// the messages that went.
    pub fn delete_matching(&mut self, filter: &ErrorFilter) -> Vec<String> {
        let hits: Vec<bool> = self.objects().map(|e| e.matches(filter)).collect();
        let at = std::cell::Cell::new(0);
        self.retain_entries(|_| {
            let i = at.replace(at.get() + 1);
            !hits.get(i).copied().unwrap_or_default()
        })
        .into_iter()
        .map(|entry| entry.2.into_owned())
        .collect()
    }

    /// Whether exactly this failure is there, whatever its message (Rails
    /// `errors.added?(:name, :too_long, count: 25)`).
    #[must_use]
    pub fn added(&self, error: &ValidationError) -> bool {
        self.objects().any(|e| e.same_failure(error))
    }

    /// Remove every failure (Rails `errors.clear`).
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether `column` has a failure (Rails `errors.include?(:title)`).
    #[must_use]
    pub fn include<C: ErrorKey>(&self, column: C) -> bool {
        let key = column.error_key();
        self.errors.iter().any(|(name, _, _)| name == key)
    }

    /// The failures of each attribute, attributes in the order they first failed
    /// (Rails `errors.group_by_attribute`).
    #[must_use]
    pub fn group_by_attribute(&self) -> Vec<(String, Vec<ValidationError>)> {
        let mut out: Vec<(String, Vec<ValidationError>)> = Vec::new();
        for error in self.objects() {
            match out.iter_mut().find(|(name, _)| *name == error.attribute) {
                Some((_, list)) => list.push(error),
                None => out.push((error.attribute.clone(), vec![error])),
            }
        }
        out
    }

    /// The object of lists `item` makes: one list for each attribute.
    pub(crate) fn listed(&self, item: impl Fn(&ValidationError) -> Value) -> Map<String, Value> {
        self.group_by_attribute()
            .into_iter()
            .map(|(name, list)| (name, list.iter().map(&item).collect()))
            .collect()
    }

    /// Rails `errors.to_hash` / `errors.as_json`: `{"title": ["can't be blank"]}`.
    #[must_use]
    pub fn to_json(&self) -> Map<String, Value> {
        self.listed(|e| e.message().into())
    }

    /// Rails `errors.as_json(full_messages: true)`: `{"title": ["Title can't be blank"]}`.
    #[must_use]
    pub fn to_json_full(&self) -> Map<String, Value> {
        self.listed(|e| e.full_message().into())
    }

    /// Rails `errors.details`: `{"title": [{"error": "too_long", "count": 25}]}`.
    #[must_use]
    pub fn details_json(&self) -> Map<String, Value> {
        self.listed(|e| e.details().into())
    }

    /// Every failure with whether its message was written by the rule or caller (not the
    /// kind's built-in text): name, kind, message, explicit.
    pub fn details_flagged(&self) -> impl Iterator<Item = (&str, &ErrorKind, &str, bool)> {
        self.errors
            .iter()
            .enumerate()
            .map(|(i, (name, kind, message))| {
                (
                    name.as_ref(),
                    kind,
                    message.as_ref(),
                    self.explicit.contains(&i),
                )
            })
    }

    /// How many failures are recorded (Rails `errors.count`).
    #[must_use]
    pub const fn len(&self) -> usize {
        self.errors.len()
    }

    /// Record a failure that is not about one column (an argument, or the record as
    /// a whole), under a name of your choosing.
    pub fn add_base(&mut self, name: impl Into<String>, message: impl Into<String>) {
        self.errors
            .push((name.into().into(), ErrorKind::Custom, message.into().into()));
        self.mark_last_explicit();
    }

    /// The messages recorded for a column: `errors.on(Review::rating)`. The result reads as a
    /// list (`is_empty`, `len`, `first`, `contains`, `to_vec`) and iterates as `&str`.
    pub fn on<C: ErrorKey>(&self, column: C) -> Messages<'_> {
        self.on_name(column.error_key())
    }

    /// The messages about the record as a whole (Rails `errors[:base]`).
    #[must_use]
    pub fn base(&self) -> Messages<'_> {
        self.on_name("base")
    }

    fn on_name(&self, key: &str) -> Messages<'_> {
        let items = self
            .errors
            .iter()
            .filter(|(name, _, _)| name == key)
            .map(|(_, _, message)| message.as_ref())
            .collect::<Vec<_>>();
        Messages { items, next: 0 }
    }

    /// True when nothing failed.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// `(name, message)` pairs in the order they were recorded.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.errors.iter().map(|(f, _, m)| (f.as_ref(), m.as_ref()))
    }
}

/// `{"name": ["can't be blank", ..], ..}`: each attribute's messages, in the order the attributes
/// first failed (Rails `errors.as_json`).
impl serde::Serialize for ValidationErrors {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.attribute_names().into_iter().map(|name| {
            let messages: Vec<&str> = self
                .iter()
                .filter_map(|(attribute, message)| (attribute == name).then_some(message))
                .collect();
            (name, messages)
        }))
    }
}

impl fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for (field, _, message) in &self.errors {
            if !first {
                f.write_str("; ")?;
            }
            first = false;
            write!(f, "{field} {message}")?;
        }
        Ok(())
    }
}

impl ValidationErrors {
    /// What Rails' `validate!` raises, and a write answers: [`Error::Validation`](super::Error::Validation),
    /// or the error of the first `strict` rule. `record.validate().map_err(ValidationErrors::into_error)?`.
    ///
    /// An explicit conversion, not a `From` impl: a second `From<_> for Error` would leave
    /// `db.transaction(async |tx| ..).await?` unable to infer its error type.
    #[must_use]
    pub fn into_error(self) -> super::Error {
        match self.first_strict() {
            None => super::Error::Validation(self),
            Some((message, None)) => super::Error::StrictValidation {
                message,
                errors: Box::new(self),
            },
            Some((message, Some(raise))) => super::Error::StrictCustom {
                error: raise(message),
                errors: Box::new(self),
            },
        }
    }
}
