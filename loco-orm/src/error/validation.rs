//! The set of validation failures a record carries (Rails `ActiveModel::Errors`).

use std::fmt;

use super::{humanize, interpolate, ErrorKey, ErrorKind, Messages};

/// Makes the error a `strict = MyError` rule raises, of the full message.
pub(super) type StrictError = fn(String) -> std::sync::Arc<dyn std::error::Error + Send + Sync>;

/// What few entries carry, by index. Boxed in [`ValidationErrors`] so an error set without any
/// stays one pointer wide: `Error` carries a `ValidationErrors` inline.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) struct Marks {
    /// The entries a `strict` rule filed: Rails raises `StrictValidationFailed` on the first.
    strict: Vec<(usize, Option<StrictError>)>,
    /// The key a message catalogue is asked for instead of the entry's kind (Rails
    /// `message: :custom_error`).
    keys: Vec<(usize, &'static str)>,
    /// Values of the rule's own for its message (`options(extra = "..")`, `%{extra}`).
    options: Vec<(usize, &'static str, String)>,
}

/// Validation failures, one entry per column or, for a rule that is not about one
/// column, per name given to `add_base`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ValidationErrors {
    pub(super) errors: Vec<(String, ErrorKind, String)>,
    /// Indices of the entries whose message the rule or caller wrote (`message = ".."`, `add`):
    /// a message catalog leaves those alone.
    pub(super) explicit: Vec<usize>,
    /// The attempted value of some entries (Rails `errors.details[:email]` `value:`), by index.
    pub(super) values: Vec<(usize, serde_json::Value)>,
    /// The value of the attribute when the entry was recorded, for every rule (Rails
    /// `generate_message` always passes `value:`, so `%{value}` fills in a message whatever the kind),
    /// by index. `values` is the subset Rails prints in `errors.details`.
    pub(super) attempts: Vec<(usize, serde_json::Value)>,
    /// What few entries carry.
    pub(super) marks: Option<Box<Marks>>,
}

impl ValidationErrors {
    /// Rails `errors.attribute_names`: the attributes that have an error, each once, in the order they were first
    /// found.
    #[must_use]
    pub fn attribute_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = Vec::new();
        for (name, _, _) in &self.errors {
            if !names.contains(&name.as_str()) {
                names.push(name);
            }
        }
        names
    }

    /// Mark every entry added since the set held `from` entries as the failure of a `strict` rule.
    #[doc(hidden)]
    pub fn mark_strict(&mut self, from: usize, raise: Option<StrictError>) {
        let entries = (from..self.errors.len()).map(|at| (at, raise));
        self.marks
            .get_or_insert_with(Box::default)
            .strict
            .extend(entries);
    }

    /// Every entry added since the set held `from` entries asks a message catalogue for `key`
    /// (Rails `message: :custom_error`).
    #[doc(hidden)]
    pub fn message_key_since(&mut self, from: usize, key: &'static str) {
        let entries = (from..self.errors.len()).map(|at| (at, key));
        self.marks
            .get_or_insert_with(Box::default)
            .keys
            .extend(entries);
    }

    /// Give every entry added since the set held `from` entries values its message may read
    /// (`%{extra}`).
    #[doc(hidden)]
    pub fn options_since(&mut self, from: usize, options: &[(&'static str, String)]) {
        for at in from..self.errors.len() {
            for (name, value) in options {
                if self.explicit.contains(&at) {
                    let text = &mut self.errors[at].2;
                    *text = text.replace(&format!("%{{{name}}}"), value);
                }
                self.marks
                    .get_or_insert_with(Box::default)
                    .options
                    .push((at, name, value.clone()));
            }
        }
    }

    /// The key entry `at` asks a catalogue for: its rule's own, else its kind's.
    pub(crate) fn message_key(&self, at: usize) -> &'static str {
        self.marks
            .iter()
            .flat_map(|m| &m.keys)
            .find(|(i, _)| *i == at)
            .map_or_else(|| self.errors[at].1.code(), |(_, key)| key)
    }

    /// `text` with the values entry `at` carries of its own.
    pub(crate) fn fill_options(&self, at: usize, text: String) -> String {
        self.marks
            .iter()
            .flat_map(|m| &m.options)
            .filter(|(i, _, _)| *i == at)
            .fold(text, |text, (_, name, value)| {
                text.replace(&format!("%{{{name}}}"), value)
            })
    }

    /// The full message of the first failure a `strict` rule filed: what Rails raises as
    /// `ActiveModel::StrictValidationFailed`. A write that meets one answers
    /// [`Error::StrictValidation`](crate::Error::StrictValidation).
    #[must_use]
    pub fn strict_failure(&self) -> Option<String> {
        self.first_strict().map(|(message, _)| message)
    }

    fn first_strict(&self) -> Option<(String, Option<StrictError>)> {
        let strict = &self.marks.as_deref()?.strict;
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
                let attribute = Self::attribute_of(&self.errors[at].0, &self.errors[at].1);
                self.errors[at].2 = interpolate(
                    &self.errors[at].2,
                    Some(&attribute),
                    count.as_deref(),
                    text.as_deref(),
                );
            }
        }
    }

    /// What `%{attribute}` reads for an entry: its attribute, or the one a confirmation confirms.
    fn attribute_of(name: &str, kind: &ErrorKind) -> String {
        match kind {
            ErrorKind::Confirmation { attribute } => attribute.clone(),
            _ => humanize(name),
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
    fn retain_entries(
        &mut self,
        keep: impl Fn(&(String, ErrorKind, String)) -> bool,
    ) -> Vec<(String, ErrorKind, String)> {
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
        if let Some(marks) = &mut self.marks {
            let to = |at: usize| map.get(at).copied().flatten();
            marks
                .strict
                .retain_mut(|(at, _)| to(*at).map(|n| *at = n).is_some());
            marks
                .keys
                .retain_mut(|(at, _)| to(*at).map(|n| *at = n).is_some());
            marks
                .options
                .retain_mut(|(at, _, _)| to(*at).map(|n| *at = n).is_some());
        }
        for list in [&mut self.values, &mut self.attempts] {
            *list = std::mem::take(list)
                .into_iter()
                .filter_map(|(at, v)| map.get(at).copied().flatten().map(|to| (to, v)))
                .collect();
        }
        gone
    }

    /// [`details`](Self::details) with the refused value, where the rule recorded one (`unique`
    /// does): Rails' `errors.details` entries `{error: :taken, value: "ann@example.com"}`.
    pub fn details_valued(
        &self,
    ) -> impl Iterator<Item = (&str, &ErrorKind, &str, Option<&serde_json::Value>)> {
        self.errors
            .iter()
            .enumerate()
            .map(|(i, (name, kind, message))| {
                let value = self.values.iter().find(|(at, _)| *at == i).map(|(_, v)| v);
                (name.as_str(), kind, message.as_str(), value)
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
            column.error_key().to_string(),
            ErrorKind::Custom,
            message.into(),
        ));
        self.explicit.push(self.errors.len() - 1);
    }

    /// Record a typed failure for a column with the kind's default message
    /// (Rails `errors.add(:title, :blank)`).
    pub fn add_kind<C: ErrorKey>(&mut self, column: C, kind: ErrorKind) {
        let message = kind.message();
        self.errors
            .push((column.error_key().to_string(), kind, message));
    }

    /// A typed failure under a name that is not a column (a relation, `errors.add(:developer, :required)`).
    pub fn add_kind_named(&mut self, name: &str, kind: ErrorKind) {
        let message = kind.message();
        self.errors.push((name.to_owned(), kind, message));
    }

    /// Record a typed failure for a column with a message of your own
    /// (Rails `errors.add(:title, :blank, message: "Empty")`).
    pub fn add_kind_with<C: ErrorKey>(&mut self, column: C, kind: ErrorKind, message: &str) {
        self.add_kind_with_named(column.error_key(), kind, message);
    }

    /// [`add_kind_with`](Self::add_kind_with) under a name that is not a column (`"base"`, a relation).
    pub fn add_kind_with_named(&mut self, name: &str, kind: ErrorKind, message: &str) {
        // `%{attribute}` and `%{count}` are filled in; `%{value}` only through
        // `Messages::generate_message`, which is given the value.
        let attribute = Self::attribute_of(name, &kind);
        let message = interpolate(message, Some(&attribute), kind.count().as_deref(), None);
        self.errors.push((name.to_owned(), kind, message));
        self.explicit.push(self.errors.len() - 1);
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
    /// (`"Author name can't be blank"`).
    #[must_use]
    pub fn full_messages(&self) -> Vec<String> {
        self.errors
            .iter()
            .map(|(field, _, message)| {
                // Rails `full_message`: an error on `:base` is the message alone.
                if field == "base" {
                    return message.clone();
                }
                // A child's error on its own base (`references[1].base`) names the association only
                // (`References[1] should be favorite`).
                let named = field.strip_suffix(".base").unwrap_or(field);
                let mut words = named.replace(['_', '.'], " ");
                if let Some(first) = words.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                format!("{words} {message}")
            })
            .collect()
    }

    /// File every failure of `inner` under `relation` (`ship.name`, or `birds[1].name` with an
    /// index), keeping its kind and message (Rails' `autosave` error merge).
    pub(crate) fn nest(&mut self, relation: &str, index: Option<usize>, inner: &Self) {
        for (name, kind, message) in &inner.errors {
            let key = match index {
                Some(i) => format!("{relation}[{i}].{name}"),
                None => format!("{relation}.{name}"),
            };
            let entry = (key, kind.clone(), message.clone());
            if !self.errors.contains(&entry) {
                self.errors.push(entry);
            }
        }
    }

    /// File one failure under a name.
    pub(crate) fn push_named(&mut self, name: &str, kind: ErrorKind) {
        let message = kind.message();
        self.errors.push((name.to_owned(), kind, message));
    }

    /// Every failure: name, kind, message (Rails `errors.details` with the messages).
    pub fn details(&self) -> impl Iterator<Item = (&str, &ErrorKind, &str)> {
        self.errors
            .iter()
            .map(|(name, kind, message)| (name.as_str(), kind, message.as_str()))
    }

    /// Drop the failures of `kind` filed under `name`: a graph's child is not blank on the
    /// foreign key its owner is about to give it.
    pub(crate) fn forgive(&mut self, name: &str, kind: &ErrorKind) {
        self.retain_entries(|entry| !(entry.0 == name && &entry.1 == kind));
    }

    /// File a failure as is.
    pub fn push_entry(&mut self, name: String, kind: ErrorKind, message: String) {
        self.errors.push((name, kind, message));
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
            .map(|entry| entry.2)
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
        let Some((name, kind, message)) = other.errors.get(index) else {
            return false;
        };
        let at = self.errors.len();
        self.errors.push((
            column.unwrap_or(name.as_str()).to_owned(),
            kind.clone(),
            message.clone(),
        ));
        if other.explicit.contains(&index) {
            self.explicit.push(at);
        }
        if let Some(marks) = &other.marks {
            let own = self.marks.get_or_insert_with(Box::default);
            let keys = marks.keys.iter().filter(|(i, _)| *i == index);
            own.keys.extend(keys.map(|(_, key)| (at, *key)));
            let options = marks.options.iter().filter(|(i, _, _)| *i == index);
            own.options
                .extend(options.map(|(_, name, value)| (at, *name, value.clone())));
        }
        if let Some((_, v)) = other.values.iter().find(|(i, _)| *i == index) {
            self.values.push((at, v.clone()));
        }
        if let Some((_, v)) = other.attempts.iter().find(|(i, _)| *i == index) {
            self.attempts.push((at, v.clone()));
        }
        true
    }

    /// Rails `errors.merge!(other)`: import every failure of `other`.
    pub fn merge(&mut self, other: &Self) {
        for index in 0..other.errors.len() {
            self.import(other, index, None);
        }
    }

    /// Whether `column` has a failure of this kind (Rails `errors.added?(:col, :kind)`).
    #[must_use]
    pub fn has_kind<C: ErrorKey>(&self, column: C, kind: &ErrorKind) -> bool {
        self.kinds_on(column).any(|k| k == kind)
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
            .map(|(_, kind, message)| (kind, message.as_str()))
    }

    /// Rails' `RecordInvalid#message`: `Validation failed: ` and the full messages, joined by `, `.
    #[must_use]
    pub fn record_invalid_message(&self) -> String {
        format!("Validation failed: {}", self.full_messages().join(", "))
    }

    /// Move another set's failures in, after these (Rails `errors.merge!`).
    pub fn append(&mut self, mut other: Self) {
        let base = self.errors.len();
        self.explicit
            .extend(other.explicit.iter().map(|i| i + base));
        self.values
            .extend(other.values.iter().map(|(i, v)| (i + base, v.clone())));
        self.attempts
            .extend(other.attempts.iter().map(|(i, v)| (i + base, v.clone())));
        if let Some(marks) = other.marks.take() {
            let own = self.marks.get_or_insert_with(Box::default);
            own.keys
                .extend(marks.keys.into_iter().map(|(i, key)| (i + base, key)));
            own.options
                .extend(marks.options.into_iter().map(|(i, n, v)| (i + base, n, v)));
        }
        self.errors.append(&mut other.errors);
    }

    /// Every failure with whether its message was written by the rule or caller (not the
    /// kind's built-in text): name, kind, message, explicit.
    pub fn details_flagged(&self) -> impl Iterator<Item = (&str, &ErrorKind, &str, bool)> {
        self.errors
            .iter()
            .enumerate()
            .map(|(i, (name, kind, message))| {
                (
                    name.as_str(),
                    kind,
                    message.as_str(),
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
            .push((name.into(), ErrorKind::Custom, message.into()));
    }

    /// The messages recorded for a column: `errors.on(Review::rating)`. The result reads as a
    /// list (`is_empty`, `len`, `first`, `contains`, `to_vec`) and iterates as `&str`.
    pub fn on<C: ErrorKey>(&self, column: C) -> Messages<'_> {
        let key = column.error_key();
        self.on_name(key)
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
            .map(|(_, _, message)| message.as_str())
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
        self.errors.iter().map(|(f, _, m)| (f.as_str(), m.as_str()))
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
