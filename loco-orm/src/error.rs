//! The one error type (SPEC §8).

use std::fmt;

/// The SQL dialect an executor talks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Dialect {
    /// SQLite: the embedded database, one file or memory.
    Sqlite,
    /// PostgreSQL: the server database.
    Postgres,
}

/// Result alias used across the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// What a write did to a row, as the hooks see it (and [`Error::Aborted`] names it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Op {
    /// `INSERT`.
    Create,
    /// `UPDATE`.
    Update,
    /// `DELETE`.
    Delete,
}

/// Who raised a statement timeout (D21).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TimeoutSource {
    /// The database server cancelled the statement.
    Server,
    /// The client gave up waiting.
    Client,
}

/// When the connection was lost (D36).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Phase {
    /// Nothing was sent; safe to retry.
    BeforeSend,
    /// Inside a transaction: the transaction is gone, its work was not committed.
    InTransaction,
    /// An autocommit write may or may not have been applied.
    AutocommitWrite,
    /// The commit was sent; the outcome is unknown.
    Commit,
}

/// A constraint violation reported by the database.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Violation {
    /// Constraint name, when the database reports one.
    pub constraint: Option<String>,
    /// Table name, when the database reports one.
    pub table: Option<String>,
    /// Column name, when the database reports one.
    pub column: Option<String>,
    /// The database's own message.
    pub message: String,
}

/// An error the database returned that has no dedicated variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatabaseError {
    /// SQLSTATE (PostgreSQL) or extended result code (SQLite), as text.
    pub code: Option<String>,
    /// The database's own message.
    pub message: String,
    /// The dialect that produced it.
    pub dialect: Dialect,
    /// The statement that was running when it failed (Rails `StatementInvalid#sql`); `None`
    /// for an error no statement caused (a connect, a pool).
    pub statement: Option<std::sync::Arc<str>>,
    /// The pool the statement ran on (Rails `StatementInvalid#connection_pool`, compared with the
    /// pool of a model's database: [`Db::pool_id`](crate::Db::pool_id)); `None` when no pool is
    /// known (a connect, a migration reading the catalog).
    pub connection_pool: Option<u64>,
}

/// Something a validation error is recorded on: a typed column constant. Every
/// `Column` is one; nothing else is.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column constant",
    note = "pass a typed column such as `Article::title`, not a string",
    note = "guide: basics §18 (validations, section by section)"
)]
#[doc(hidden)]
pub trait ErrorKey {
    /// The name the error is filed under.
    fn error_key(self) -> &'static str;
}

/// Why a validation rule failed: Rails' error `type` (`errors.add(:title, :blank)`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// `presence`: nil, empty or blank.
    Blank,
    /// `absence`: a value was given.
    Present,
    /// `acceptance`: the value is not an accepted one (Rails `:accepted`).
    Accepted,
    /// `length(min)`: shorter than `count`.
    TooShort {
        /// The shortest length the rule accepts (Rails `minimum`), interpolated into the message as `%{count}`.
        count: usize,
    },
    /// `length(max)`: longer than `count`.
    TooLong {
        /// The longest length the rule accepts (Rails `maximum`), interpolated into the message as `%{count}`.
        count: usize,
    },
    /// `length(is)`: not exactly `count`.
    WrongLength {
        /// The exact length the rule demands (Rails `is`), interpolated into the message as `%{count}`.
        count: usize,
    },
    /// `numericality(in = a..=b)`: outside the range (Rails `:in`, "must be in 1..5").
    In {
        /// The accepted range as written in the message (`1..5`).
        count: String,
    },
    /// `range(min)`: not above or at the bound.
    GreaterThanOrEqualTo {
        /// The lower bound, inclusive, as the message prints it (Rails `greater_than_or_equal_to`).
        count: String,
    },
    /// `range(max)`: above the bound.
    LessThanOrEqualTo {
        /// The upper bound, inclusive, as the message prints it (Rails `less_than_or_equal_to`).
        count: String,
    },
    /// `numericality(greater_than)`: not above the bound (Rails `:greater_than`).
    GreaterThan {
        /// The lower bound, exclusive, as the message prints it (Rails `greater_than`).
        count: String,
    },
    /// `numericality(less_than)`: not below the bound (Rails `:less_than`).
    LessThan {
        /// The upper bound, exclusive, as the message prints it (Rails `less_than`).
        count: String,
    },
    /// `numericality(equal_to)`: not the value (Rails `:equal_to`).
    EqualTo {
        /// The one value the number may have, as the message prints it (Rails `equal_to`).
        count: String,
    },
    /// `numericality(other_than)`: the forbidden value (Rails `:other_than`).
    OtherThan {
        /// The one value the number may not have, as the message prints it (Rails `other_than`).
        count: String,
    },
    /// `numericality(odd)`: the number is even.
    Odd,
    /// `numericality(even)`: the number is odd.
    Even,
    /// `numericality(only_integer)`: a fraction (Rails `:not_an_integer`).
    NotAnInteger,
    /// `inclusion`: not in the list.
    Inclusion,
    /// `exclusion`: in the list.
    Exclusion,
    /// `format` or `custom` said no.
    Invalid,
    /// `unique`: another row has the value.
    Taken,
    /// A required `belongs_to` whose parent is missing or unset (Rails `:required`).
    Required,
    /// `numericality`: the value is not a number; `value` is what was rejected (`None` for the
    /// NULL of a typed number column, Rails' `value: nil`).
    NotANumber {
        /// The text that failed to parse as a number; `None` when there was no text to show.
        value: Option<String>,
    },
    /// `dependent: :restrict_with_error`: the owner still has `relation` rows (`many`: a
    /// collection, else a single row). The message names the relation, so a message catalog can
    /// rename it (`activerecord.attributes.<model>.<relation>`).
    Restricted {
        /// The name of the association whose rows still exist (the one `dependent: :restrict_with_error` guards).
        relation: &'static str,
        /// `true` for a `has_many` (`restrict_dependent_destroy.has_many`), `false` for a `has_one`.
        many: bool,
    },
    /// A message of the caller's own (`errors.add(column, "text")`, a `custom` rule).
    Custom,
}

impl ErrorKind {
    /// The `%{count}` of the kind, when it has one.
    #[must_use]
    pub fn count(&self) -> Option<String> {
        match self {
            Self::TooShort { count } | Self::TooLong { count } | Self::WrongLength { count } => {
                Some(count.to_string())
            }
            Self::In { count }
            | Self::GreaterThanOrEqualTo { count }
            | Self::LessThanOrEqualTo { count }
            | Self::GreaterThan { count }
            | Self::LessThan { count }
            | Self::EqualTo { count }
            | Self::OtherThan { count } => Some(count.clone()),
            _ => None,
        }
    }

    /// Rails' error type, the stable name an API puts in a 422 body: `blank`, `present`,
    /// `too_short`, `too_long`, `wrong_length`, `greater_than_or_equal_to`,
    /// `less_than_or_equal_to`, `inclusion`, `exclusion`, `invalid`, `taken`, `not_a_number`, `custom`.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Blank => "blank",
            Self::Present => "present",
            Self::Accepted => "accepted",
            Self::TooShort { .. } => "too_short",
            Self::TooLong { .. } => "too_long",
            Self::WrongLength { .. } => "wrong_length",
            Self::In { .. } => "in",
            Self::GreaterThanOrEqualTo { .. } => "greater_than_or_equal_to",
            Self::LessThanOrEqualTo { .. } => "less_than_or_equal_to",
            Self::GreaterThan { .. } => "greater_than",
            Self::LessThan { .. } => "less_than",
            Self::EqualTo { .. } => "equal_to",
            Self::OtherThan { .. } => "other_than",
            Self::Odd => "odd",
            Self::Even => "even",
            Self::NotAnInteger => "not_an_integer",
            Self::Inclusion => "inclusion",
            Self::Exclusion => "exclusion",
            Self::Invalid => "invalid",
            Self::Taken => "taken",
            // Rails files a required belongs_to as `errors.add(name, :blank, message: :required)`
            // (associations/builder/belongs_to.rb): the type is `blank`, only the text is "must exist".
            Self::Required => "blank",
            Self::NotANumber { .. } => "not_a_number",
            Self::Restricted { many: true, .. } => "restrict_dependent_destroy.has_many",
            Self::Restricted { many: false, .. } => "restrict_dependent_destroy.has_one",
            Self::Custom => "custom",
        }
    }

    /// Rails' default English message for the kind.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Blank => "can't be blank".into(),
            Self::Present => "must be blank".into(),
            Self::Accepted => "must be accepted".into(),
            Self::TooShort { count } => format!(
                "is too short (minimum is {count} character{})",
                if *count == 1 { "" } else { "s" }
            ),
            Self::TooLong { count } => format!(
                "is too long (maximum is {count} character{})",
                if *count == 1 { "" } else { "s" }
            ),
            Self::WrongLength { count } => format!(
                "is the wrong length (should be {count} character{})",
                if *count == 1 { "" } else { "s" }
            ),
            Self::In { count } => format!("must be in {count}"),
            Self::GreaterThanOrEqualTo { count } => {
                format!("must be greater than or equal to {count}")
            }
            Self::LessThanOrEqualTo { count } => format!("must be less than or equal to {count}"),
            Self::GreaterThan { count } => format!("must be greater than {count}"),
            Self::LessThan { count } => format!("must be less than {count}"),
            Self::EqualTo { count } => format!("must be equal to {count}"),
            Self::OtherThan { count } => format!("must be other than {count}"),
            Self::Odd => "must be odd".into(),
            Self::Even => "must be even".into(),
            Self::NotAnInteger => "must be an integer".into(),
            Self::Inclusion => "is not included in the list".into(),
            Self::Exclusion => "is reserved".into(),
            Self::Invalid => "is invalid".into(),
            Self::Taken => "has already been taken".into(),
            Self::Required => "must exist".into(),
            Self::NotANumber { .. } => "is not a number".into(),
            Self::Restricted { relation, many } => {
                Self::restricted_text(&humanize(relation).to_lowercase(), *many)
            }
            Self::Custom => String::new(),
        }
    }

    /// Rails' `restrict_dependent_destroy` text with the relation's name filled in.
    pub(crate) fn restricted_text(record: &str, many: bool) -> String {
        if many {
            format!("Cannot delete record because dependent {record} exist")
        } else {
            format!("Cannot delete record because a dependent {record} exists")
        }
    }
}

/// Validation failures, one entry per column or, for a rule that is not about one
/// column, per name given to `add_base`.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ValidationErrors {
    errors: Vec<(String, ErrorKind, String)>,
    /// Indices of the entries whose message the rule or caller wrote (`message = ".."`, `add`):
    /// a message catalog leaves those alone.
    explicit: Vec<usize>,
    /// The attempted value of some entries (Rails `errors.details[:email]` `value:`), by index.
    values: Vec<(usize, serde_json::Value)>,
    /// The value of the attribute when the entry was recorded, for every rule (Rails
    /// `generate_message` always passes `value:`, so `%{value}` fills in a message whatever the kind),
    /// by index. `values` is the subset Rails prints in `errors.details`.
    attempts: Vec<(usize, serde_json::Value)>,
    /// Entries a `strict` rule filed, by index: Rails raises `StrictValidationFailed` on the first.
    strict: Vec<usize>,
}

impl Error {
    /// Rails' message of `ConnectionNotDefined` (`connection_handler.rb:216-229`): the selector names the shard unless it
    /// is `default`, the role unless it is `writing`, and the connection unless it is `ActiveRecord::Base`.
    #[must_use]
    pub fn connection_not_defined_text(connection_name: &str, shard: &str, role: &str) -> String {
        let selector = [
            (shard != "default").then(|| format!("'{shard}' shard")),
            (role != "writing").then(|| format!("'{role}' role")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" and ");
        let selector = [
            (connection_name != "ActiveRecord::Base").then(|| connection_name.to_owned()),
            (!selector.is_empty()).then_some(selector),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" with ");
        let selector = if selector.is_empty() {
            String::new()
        } else {
            format!(" for {selector}")
        };
        format!("No database connection defined{selector}.")
    }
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
    pub fn mark_strict(&mut self, from: usize) {
        self.strict.extend(from..self.errors.len());
    }

    /// The full message of the first failure a `strict` rule filed: what Rails raises as
    /// `ActiveModel::StrictValidationFailed`. A write that meets one answers [`Error::StrictValidation`].
    #[must_use]
    pub fn strict_failure(&self) -> Option<String> {
        let at = *self.strict.iter().min()?;
        self.full_messages().into_iter().nth(at)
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
                let attribute = humanize(&self.errors[at].0);
                self.errors[at].2 = interpolate(
                    &self.errors[at].2,
                    Some(&attribute),
                    count.as_deref(),
                    text.as_deref(),
                );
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
        // `%{attribute}` and `%{count}` are filled in (D221); `%{value}` only through
        // `Messages::generate_message`, which is given the value.
        let key = column.error_key();
        let message = interpolate(message, Some(&humanize(key)), kind.count().as_deref(), None);
        self.errors.push((key.to_string(), kind, message));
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
    /// index), keeping its kind and message (Rails' `autosave` error merge, D114).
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
    /// foreign key its owner is about to give it (D235).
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
    pub(crate) fn under<'a>(
        &'a self,
        name: impl Into<String>,
    ) -> impl Iterator<Item = (&'a ErrorKind, &'a str)> + 'a {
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

/// Why a deprecated association was used (Rails' `context:` of
/// `ActiveRecord::Associations::Deprecation.report`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseContext {
    /// The association's own method was called (`car.deprecated_tires`).
    Method(MethodKind),
    /// `dependent:` has a side effect through it.
    Dependent,
    /// `touch:` has a side effect through it.
    Touch,
    /// It is a hop of a `through` association: `association` is the `through` one,
    /// declared on `model`.
    Through {
        /// The `through` association whose chain contains the deprecated one.
        association: &'static str,
        /// The model it is declared on.
        model: &'static str,
    },
    /// A query preloads records through it.
    Preload,
    /// A query joins its table.
    Join,
}

/// Which of an association's methods was called (the `Method` context of a report).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MethodKind {
    /// The reader or query (`tires`).
    Read,
    /// The writer (`tires=`, `tire=`).
    Assign,
    /// The creator (`create_tire`).
    Create,
    /// The builder (`build_tire`, D540).
    Build,
    /// The ids reader (`tire_ids`).
    Ids,
    /// The ids writer (`tire_ids=`).
    SetIds,
    /// The nested-attributes writer (`tires_attributes=`, D2807).
    NestedAttributes,
    /// `reload_tire`: the target read again.
    Reload,
    /// `reset_tire`: the cached target forgotten (nothing is cached here, so the next read is a query).
    Reset,
    /// `tire_changed?`: the association's link has pending changes.
    Changed,
    /// `tire_previously_changed?`: the last save changed the association's link.
    PreviouslyChanged,
}

/// One use of a deprecated association, reported to the database handle that runs
/// the statement (or the load) that makes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AssociationUse {
    /// The model the association is declared on.
    pub model: &'static str,
    /// The name of the association that was assigned.
    pub association: &'static str,
    /// Why it was reached.
    pub context: UseContext,
}

/// The singular of an association name, for the `..._ids` method names: `tires` is `tire`,
/// `categories` is `category`.
fn singular(name: &str) -> String {
    name.strip_suffix("ies").map_or_else(
        || name.strip_suffix('s').unwrap_or(name).to_owned(),
        |stem| format!("{stem}y"),
    )
}

impl AssociationUse {
    /// Rails' report message: `The association Car#deprecated_tires is deprecated, ...`.
    #[must_use]
    pub fn message(&self) -> String {
        let why = match self.context {
            UseContext::Method(kind) => {
                let name = self.association;
                let method = match kind {
                    MethodKind::Read => name.to_owned(),
                    MethodKind::Assign => format!("{name}="),
                    MethodKind::Create => format!("create_{name}"),
                    MethodKind::Build => format!("build_{name}"),
                    MethodKind::Ids => format!("{}_ids", singular(name)),
                    MethodKind::SetIds => format!("{}_ids=", singular(name)),
                    MethodKind::NestedAttributes => format!("{name}_attributes="),
                    MethodKind::Reload => format!("reload_{name}"),
                    MethodKind::Reset => format!("reset_{name}"),
                    MethodKind::Changed => format!("{name}_changed?"),
                    MethodKind::PreviouslyChanged => format!("{name}_previously_changed?"),
                };
                format!("the method {method} was invoked")
            }
            UseContext::Dependent => ":dependent has a side effect here".to_owned(),
            UseContext::Touch => ":touch has a side effect here".to_owned(),
            UseContext::Through { association, model } => {
                format!("referenced as nested association of the through {model}#{association}")
            }
            UseContext::Preload => "referenced in query to preload records".to_owned(),
            UseContext::Join => "referenced in query to join its table".to_owned(),
        };
        format!(
            "The association {}#{} is deprecated, {why}",
            self.model, self.association
        )
    }
}

/// The messages one column carries ([`ValidationErrors::on`]): a list that also iterates.
#[derive(Clone, Debug)]
pub struct Messages<'a> {
    items: Vec<&'a str>,
    next: usize,
}

impl<'a> Messages<'a> {
    /// How many messages remain.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len() - self.next
    }

    /// True when the column has no message.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The first message.
    #[must_use]
    pub fn first(&self) -> Option<&'a str> {
        self.items.get(self.next).copied()
    }

    /// True when `message` is one of them.
    #[must_use]
    pub fn contains(&self, message: &str) -> bool {
        self.items[self.next..].contains(&message)
    }

    /// The remaining messages, by reference; the list stays usable afterwards.
    pub fn iter(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.items[self.next..].iter().copied()
    }

    /// The remaining messages, owned by the caller.
    #[must_use]
    pub fn to_vec(&self) -> Vec<&'a str> {
        self.items[self.next..].to_vec()
    }
}

impl<'a> Iterator for Messages<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let item = self.items.get(self.next).copied();
        if item.is_some() {
            self.next += 1;
        }
        item
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len(), Some(self.len()))
    }
}

/// Every failure loco-orm reports.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Error {
    /// A row that had to exist does not.
    NotFound {
        /// The model.
        model: &'static str,
        /// What `find` looked for (Rails' `RecordNotFound` message names the key column and the
        /// ids, D249); `None` for the finders whose message names nothing more.
        lookup: Option<Box<KeyLookup>>,
    },
    /// A column of a [`Partial`](crate::Partial) record was read that the select did not name (Rails
    /// `MissingAttributeError`).
    MissingAttribute {
        /// The model the partial record belongs to.
        model: &'static str,
        /// The column the select did not name.
        column: &'static str,
    },
    /// A deprecated association was used while the mode is `Raise` (SPEC §7.8).
    DeprecatedAssociation(AssociationUse),
    /// `reverse_order` on a query with no order, whose model has no `implicit_order_column` and no primary
    /// key (Rails `ActiveRecord::IrreversibleOrderError`).
    IrreversibleOrder {
        /// The model.
        model: &'static str,
    },
    /// `reverse_order` of a raw order text Rails cannot reverse (a function of several arguments, `NULLS FIRST`;
    /// `Order "concat(a, b)" cannot be reversed automatically`).
    IrreversibleOrderText {
        /// The order text.
        order: String,
    },
    /// An async aggregate (`count_async`, `sum_async`, `ids_async`, pluck, pick) was started inside an open,
    /// joinable transaction on a pool that runs statements concurrently (Rails
    /// `ActiveRecord::AsynchronousQueryInsideTransactionError`). `load_async` is not an error there:
    /// it runs in the foreground.
    AsynchronousQueryInsideTransaction,
    /// A record marked `strict_loading` was asked to read an association it did not preload
    /// (Rails `ActiveRecord::StrictLoadingViolationError`, D1326). No statement was sent.
    StrictLoading {
        /// The model of the strict record.
        model: &'static str,
        /// The association asked for.
        association: &'static str,
        /// The model the association reads (Rails names the class in the message).
        target: &'static str,
    },
    /// `one()` matched more than one row.
    MultipleRows {
        /// The model whose query matched more than one row.
        model: &'static str,
    },
    /// A class with no table (Rails `TableNotSpecified`): `columns_hash` of an abstract class.
    TableNotSpecified {
        /// The abstract class (`Base`) that was asked for its table.
        class: &'static str,
    },
    /// Optimistic lock failure. `action` is Rails' `attempted_action`: `update`, `destroy` or `touch`.
    Stale {
        /// The model of the record that changed under the writer.
        model: &'static str,
        /// The record's primary key, printed as the message prints it.
        key: String,
        /// The write that was attempted: `update`, `destroy` or `touch` (Rails `attempted_action`).
        action: &'static str,
    },
    /// A `before_*` hook stopped the write (Rails `throw :abort`: `save` answers false,
    /// `save!` raises `RecordNotSaved`). No statement was sent.
    Aborted {
        /// The model whose write a `before_*` hook stopped.
        model: &'static str,
        /// The write that was stopped: create, update or destroy.
        operation: Op,
    },
    /// Replacing a collection (`firm.accounts = [..]`) could not save one of the new members: a
    /// failed validation or a `before_*` hook that stopped it (Rails `RecordNotSaved`). The
    /// replacement is undone. Labelled `aborted`, like [`Error::Aborted`].
    ReplaceNotSaved {
        /// The association being replaced (`firm.accounts = [..]`).
        association: &'static str,
    },
    /// Assigning a `has_one` target (`pirate.ship = ship`) could not save the new record
    /// (`Failed to save the new associated ship.`) or could not release the existing one
    /// (`Failed to remove the existing associated ship. The record failed to save after its
    /// foreign key was set to nil.`); Rails `RecordNotSaved`. The assignment is undone.
    /// Labelled `aborted`.
    HasOneNotSaved {
        /// The `has_one` association being assigned.
        association: &'static str,
        /// `true` when the record that could not be released is the existing target; `false` when the new record could not be saved.
        existing: bool,
    },
    /// Replacing a collection could not destroy a member that leaves it: its `before_destroy`
    /// hook stopped it (Rails `RecordNotDestroyed`). The replacement is undone. Labelled `aborted`.
    NotDestroyed {
        /// The model of the record that was not destroyed.
        model: &'static str,
        /// The record's primary key, printed as the message prints it.
        key: String,
    },
    /// Validation failed before any statement was sent.
    Validation(ValidationErrors),
    /// A rule declared `strict` failed (Rails `ActiveModel::StrictValidationFailed`): the first such failure, as its full
    /// message. Labelled `strict_validation`.
    StrictValidation {
        /// `Name can't be blank`.
        message: String,
        /// Every failure, the strict one marked ([`ValidationErrors::strict_failure`]).
        errors: Box<ValidationErrors>,
    },
    /// A stored value could not be decoded into the declared Rust type.
    Decode {
        /// The model whose row was being read.
        model: &'static str,
        /// The column whose stored value did not fit the declared type.
        column: String,
        /// What the decoder said about the value.
        message: String,
    },
    /// Unique or primary-key violation.
    UniqueViolation(Violation),
    /// Foreign-key violation.
    ForeignKeyViolation(Violation),
    /// NOT NULL violation.
    NotNullViolation(Violation),
    /// CHECK violation.
    CheckViolation(Violation),
    /// Exclusion constraint violation (PostgreSQL).
    ExclusionViolation(Violation),
    /// A numeric or date value is outside the column's range.
    ValueOutOfRange {
        /// The column the value was written to; `None` when the database does not name it.
        column: Option<String>,
        /// The database's own message (`integer out of range`).
        message: String,
    },
    /// A string is longer than the column allows.
    ValueTooLong {
        /// The column the value was written to; `None` when the database does not name it.
        column: Option<String>,
        /// The database's own message (`value too long for type character varying(5)`).
        message: String,
    },
    /// The database chose this statement as a deadlock victim.
    Deadlock,
    /// Serializable or repeatable-read conflict.
    SerializationFailure,
    /// A lock could not be taken in time.
    LockTimeout,
    /// The statement ran past its deadline.
    StatementTimeout {
        /// What set the deadline that passed: the pool's statement timeout or the query's own.
        by: TimeoutSource,
    },
    /// The PostgreSQL transaction is aborted; only rollback is accepted.
    TransactionAborted,
    /// A write reached a read-only connection (Rails `ActiveRecord::ReadOnlyError`, whose message
    /// is `Write query attempted while in readonly mode: <sql>`). `sql` is empty when the
    /// database itself refused the write.
    ReadOnly {
        /// The statement that was refused; empty when the database itself refused the write.
        sql: String,
    },
    /// A `create` or `update` through a [`Suppressed`](crate::Suppressed) executor: Rails'
    /// `Model.suppress { .. }` makes the save a no-op, and here the write is not made.
    Suppressed {
        /// The model whose save was suppressed.
        model: &'static str,
    },
    /// A transaction isolation level cannot be applied: a block already inside a
    /// transaction asked for another level, or the dialect has none to set (Rails
    /// `TransactionIsolationError`).
    TransactionIsolation(&'static str),
    /// `commit` was called after `set_rollback_only`; the work was rolled back.
    RolledBack,
    /// The connection was lost.
    ConnectionLost {
        /// Where in the statement's life the connection went: before it was sent, while it ran, or after.
        phase: Phase,
    },
    /// The database the URL names does not exist (Rails `NoDatabaseError`; PostgreSQL `3D000`).
    NoDatabase {
        /// The database name.
        name: String,
    },
    /// No connection became free in time (Rails `ConnectionTimeoutError`).
    PoolTimeout {
        /// The acquire timeout of the pool.
        timeout: std::time::Duration,
        /// How long the caller waited.
        waited: std::time::Duration,
    },
    /// `disconnect` or `clear_reloadable_connections` could not get every connection back in time (Rails
    /// `ExclusiveConnectionTimeoutError`).
    ExclusiveConnectionTimeout {
        /// The pool's checkout timeout.
        timeout: std::time::Duration,
    },
    /// The pool was closed.
    PoolClosed,
    /// A `load_async` query was started inside an executor scope that has ended
    /// ([`Db::with_executor`](crate::Db::with_executor)): Rails `FutureResult::Canceled`.
    AsyncCanceled,
    /// The server raised a warning and the policy is `Raise` (Rails `SQLWarning`, D1987).
    Warning(Box<Warning>),
    /// Bad URL, bad options, or misuse detected before a statement was sent.
    Configuration(String),
    /// Rails `ConnectionNotDefined`: no database is registered for the connection name, shard and role asked for
    /// (`connected_to(role: :reading, shard: :foo)`). Carries Rails' `connection_name`, `shard` and `role`.
    ConnectionNotDefined {
        /// The base the lookup was for (`ActiveRecord::Base`).
        connection_name: String,
        /// The shard asked for (`default` when none was).
        shard: String,
        /// The role asked for (`writing` when none was).
        role: String,
    },
    /// A file could not be read, written or removed (migration files, the schema dump and
    /// cache): the path and what the operating system said (D250).
    Io {
        /// The file or directory that could not be used.
        path: String,
        /// The operating system's error kind (`NotFound`, `PermissionDenied`, ..).
        kind: std::io::ErrorKind,
        /// What the operating system said.
        message: String,
    },
    /// `delete_all` or `update_all` on a query with no filter, without `.all_rows()`.
    UnfilteredWrite {
        /// The write that was refused: `delete_all` or `update_all`.
        operation: &'static str,
    },
    /// Nested attributes named more records than the relation's `limit` allows (Rails
    /// `NestedAttributes::TooManyRecords`).
    TooManyRecords {
        /// The association the nested attributes were given for.
        relation: &'static str,
        /// The `limit` the association allows (Rails `accepts_nested_attributes_for limit:`).
        limit: usize,
        /// How many records were named.
        given: usize,
    },
    /// A signed message did not verify (Rails `ActiveSupport::MessageVerifier::InvalidSignature`,
    /// D241): `mismatched digest`, `mismatched purpose`, `expired` or `invalid message`.
    InvalidSignature(&'static str),
    /// A reflection asked for the primary key of a model that has none (Rails
    /// `ActiveRecord::UnknownPrimaryKey`: "Unknown primary key for table edges in model Edge.").
    UnknownPrimaryKey {
        /// The model that has no primary key.
        model: &'static str,
        /// The table that has none.
        table: &'static str,
    },
    /// `dependent: :restrict_with_exception`: the record still has `relation` rows
    /// (Rails `ActiveRecord::DeleteRestrictionError`, "Cannot delete record because of dependent
    /// `relation`"); the delete did not happen.
    DeleteRestricted {
        /// The association whose rows still exist (`dependent: :restrict_with_exception`).
        relation: &'static str,
    },
    /// A string attribute name no column, alias or attribute of the model answers to (Rails
    /// `ActiveModel::UnknownAttributeError`: "unknown attribute 'x' for Book.").
    UnknownAttribute {
        /// The model that was asked for the attribute.
        model: &'static str,
        /// The name that no column, alias or attribute answers to.
        name: String,
    },
    /// Ruby `NoMethodError` on an attribute method that is not defined (`undefined method 'x' for an instance of Book`).
    NoMethod {
        /// The model the method was called on.
        model: &'static str,
        /// The attribute method that is not defined.
        name: String,
    },
    /// Multiparameter attributes that could not be assigned (Rails `ActiveRecord::MultiparameterAssignmentErrors`).
    MultiparameterAssignment(MultiparameterErrors),
    /// Nested attributes named an id the owner does not have (Rails `RecordNotFound`:
    /// "Couldn't find Ship with ID=1 for Pirate with ID=2").
    NestedNotFound {
        /// The association the nested attributes were given for.
        relation: &'static str,
        /// The model of the record that was named but is not there.
        model: &'static str,
        /// The id the nested attributes named.
        id: String,
        /// The model that owns the association.
        owner: &'static str,
        /// The owner record's id.
        owner_id: String,
    },
    /// The dialect cannot do this.
    Unsupported {
        /// What was asked for (`sequences`, `schemas`, ..).
        feature: &'static str,
        /// The dialect that lacks it.
        dialect: Dialect,
    },
    /// A migration cannot be reversed.
    Irreversible {
        /// The version of the migration that cannot be reversed.
        version: i64,
        /// The operation inside it that has no inverse.
        operation: String,
    },
    /// Another process holds the migration lock.
    MigrationLocked,
    /// Rails `ConcurrentMigrationError`: the migration lock could not be released, another process
    /// took it.
    ConcurrentMigration,
    /// A destructive task against a database whose stored environment is protected
    /// (Rails `ProtectedEnvironmentError`, D229).
    ProtectedEnvironment {
        /// The protected environment the database was last run in (`production`).
        environment: String,
    },
    /// A destructive task against a database last run in another environment than the
    /// current one (Rails `EnvironmentMismatchError`, D229).
    EnvironmentMismatch {
        /// The environment the task is running in.
        current: String,
        /// The environment recorded in the database's `ar_internal_metadata`.
        stored: String,
    },
    /// The database has migrations but no stored environment
    /// (Rails `NoEnvironmentInSchemaError`, D229).
    NoEnvironmentInSchema,
    /// A migration stopped half way.
    MigrationDirty {
        /// The version of the migration that stopped half way.
        version: i64,
        /// How many of its operations had run when it stopped.
        completed_operations: u32,
    },
    /// `up_to`, `down_to` or `Migrator::run` named a version that is not in the code
    /// (Rails `UnknownMigrationVersionError`).
    UnknownMigrationVersion {
        /// The version that is not in the code.
        version: i64,
    },
    /// A migration's version is not a `YYYYMMDDHHMMSS` timestamp below tomorrow's (Rails
    /// `InvalidMigrationTimestampError`, D239). `limit` is that bound as a number.
    InvalidMigrationTimestamp {
        /// The version that is not a valid timestamp.
        version: i64,
        /// The migration's name.
        name: String,
        /// Tomorrow's date as `YYYYMMDDHHMMSS`, the bound the version must stay below.
        limit: i64,
    },
    /// `Migrator::check_pending` found migrations that are not applied (Rails
    /// `PendingMigrationError`); `versions` in order.
    PendingMigrations {
        /// The versions that are not applied, in the order they would run.
        versions: Vec<i64>,
    },
    /// Any other database error.
    Database(DatabaseError),
}

/// The key a `find` looked for and found nothing under (D249).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyLookup {
    /// The key column; a composite key lists its columns, which Rails prints as an array.
    pub columns: Vec<&'static str>,
    /// The ids asked for, each as Rails' `inspect` writes it.
    pub ids: Vec<String>,
    /// How many rows the lookup found.
    pub found: usize,
    /// The relation's own conditions as Rails prints them after the ids,
    /// `[WHERE "books"."pages" BETWEEN ? AND ?]` (none when the relation has no `WHERE`).
    pub conditions: Option<String>,
}

impl Error {
    /// A write refused on a read-only connection; `sql` is the statement that was not sent.
    #[must_use]
    pub fn read_only(sql: &str) -> Self {
        Self::ReadOnly {
            sql: sql.to_string(),
        }
    }

    /// The SQL of the statement a database error came from (Rails `StatementInvalid#sql`).
    #[must_use]
    pub fn statement(&self) -> Option<&str> {
        match self {
            Self::Database(e) => e.statement.as_deref(),
            _ => None,
        }
    }

    /// The pool a database error's statement ran on (Rails `StatementInvalid#connection_pool`),
    /// comparable with [`Db::pool_id`](crate::Db::pool_id).
    #[must_use]
    pub const fn connection_pool(&self) -> Option<u64> {
        match self {
            Self::Database(e) => e.connection_pool,
            _ => None,
        }
    }

    /// Record the pool a database error came from, unless one is already named.
    #[must_use]
    pub fn in_pool(mut self, pool: u64) -> Self {
        if let Self::Database(e) = &mut self {
            e.connection_pool.get_or_insert(pool);
        }
        self
    }

    /// A row that had to exist does not (`NotFound` without a key to name).
    #[must_use]
    pub const fn not_found(model: &'static str) -> Self {
        Self::NotFound {
            model,
            lookup: None,
        }
    }

    /// A row that had to exist does not, under a relation's conditions (Rails `find_by!`, `first!`,
    /// `take!`, `sole`: `Couldn't find Book with [WHERE ..]`).
    #[must_use]
    pub fn not_found_where(model: &'static str, conditions: Option<String>) -> Self {
        match conditions {
            None => Self::not_found(model),
            Some(conditions) => Self::NotFound {
                model,
                lookup: Some(Box::new(KeyLookup {
                    columns: Vec::new(),
                    ids: Vec::new(),
                    found: 0,
                    conditions: Some(conditions),
                })),
            },
        }
    }

    /// A row that had to exist does not.
    #[must_use]
    pub const fn is_not_found(&self) -> bool {
        matches!(self, Self::NotFound { .. })
    }

    /// A unique or primary-key violation.
    #[must_use]
    pub const fn is_unique_violation(&self) -> bool {
        matches!(self, Self::UniqueViolation(_))
    }

    /// The validation failures, when validation stopped the write.
    #[must_use]
    pub const fn validation(&self) -> Option<&ValidationErrors> {
        match self {
            Self::Validation(errors) => Some(errors),
            Self::StrictValidation { errors, .. } => Some(errors),
            _ => None,
        }
    }

    /// True when sending the same work again can succeed.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::Deadlock
                | Self::SerializationFailure
                | Self::LockTimeout
                | Self::PoolTimeout { .. }
                | Self::ExclusiveConnectionTimeout { .. }
                | Self::ConnectionLost {
                    phase: Phase::BeforeSend | Phase::InTransaction
                }
        )
    }

    /// True when the work may or may not have been applied.
    #[must_use]
    pub const fn outcome_unknown(&self) -> bool {
        matches!(
            self,
            Self::ConnectionLost {
                phase: Phase::Commit | Phase::AutocommitWrite
            }
        )
    }

    /// The violated constraint's name, when the database reported one.
    #[must_use]
    pub fn constraint(&self) -> Option<&str> {
        match self {
            Self::UniqueViolation(v)
            | Self::ForeignKeyViolation(v)
            | Self::NotNullViolation(v)
            | Self::CheckViolation(v)
            | Self::ExclusionViolation(v) => v.constraint.as_deref(),
            _ => None,
        }
    }

    /// A short, stable label for metrics and logs.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::NotFound { .. } => "not_found",
            Self::MultipleRows { .. } => "multiple_rows",
            Self::Stale { .. } => "stale",
            Self::TableNotSpecified { .. } => "table_not_specified",
            Self::Aborted { .. } => "aborted",
            Self::ReplaceNotSaved { .. } | Self::HasOneNotSaved { .. } => "aborted",
            Self::NotDestroyed { .. } => "aborted",
            Self::Validation(_) => "validation",
            Self::StrictValidation { .. } => "strict_validation",
            Self::Decode { .. } => "decode",
            Self::UniqueViolation(_) => "unique_violation",
            Self::ForeignKeyViolation(_) => "foreign_key_violation",
            Self::NotNullViolation(_) => "not_null_violation",
            Self::CheckViolation(_) => "check_violation",
            Self::ExclusionViolation(_) => "exclusion_violation",
            Self::ValueOutOfRange { .. } => "value_out_of_range",
            Self::ValueTooLong { .. } => "value_too_long",
            Self::Deadlock => "deadlock",
            Self::SerializationFailure => "serialization_failure",
            Self::LockTimeout => "lock_timeout",
            Self::StatementTimeout { .. } => "statement_timeout",
            Self::TransactionAborted => "transaction_aborted",
            Self::ReadOnly { .. } => "read_only",
            Self::Suppressed { .. } => "suppressed",
            Self::MissingAttribute { .. } => "missing_attribute",
            Self::TransactionIsolation(_) => "transaction_isolation",
            Self::DeprecatedAssociation(_) => "deprecated_association",
            Self::StrictLoading { .. } => "strict_loading",
            Self::AsynchronousQueryInsideTransaction => "asynchronous_query_inside_transaction",
            Self::IrreversibleOrder { .. } | Self::IrreversibleOrderText { .. } => {
                "irreversible_order"
            }
            Self::RolledBack => "rolled_back",
            Self::ConnectionLost { .. } => "connection_lost",
            Self::NoDatabase { .. } => "no_database",
            Self::PoolTimeout { .. } => "pool_timeout",
            Self::ExclusiveConnectionTimeout { .. } => "exclusive_connection_timeout",
            Self::PoolClosed => "pool_closed",
            Self::AsyncCanceled => "async_canceled",
            Self::Warning(_) => "warning",
            Self::Configuration(_) | Self::ConnectionNotDefined { .. } => "configuration",
            Self::Io { .. } => "io",
            Self::UnfilteredWrite { .. } => "unfiltered_write",
            Self::TooManyRecords { .. } => "too_many_records",
            Self::UnknownPrimaryKey { .. } => "unknown_primary_key",
            Self::UnknownAttribute { .. } => "unknown_attribute",
            Self::NoMethod { .. } => "no_method",
            Self::MultiparameterAssignment(_) => "multiparameter_assignment",
            Self::InvalidSignature(_) => "invalid_signature",
            Self::NestedNotFound { .. } => "not_found",
            Self::DeleteRestricted { .. } => "delete_restricted",
            Self::Unsupported { .. } => "unsupported",
            Self::Irreversible { .. } => "irreversible",
            Self::MigrationLocked => "migration_locked",
            // Rails raises `ConcurrentMigrationError` for a lock held elsewhere and for a lock that cannot be released.
            Self::ConcurrentMigration => "migration_locked",
            Self::ProtectedEnvironment { .. } => "protected_environment",
            Self::EnvironmentMismatch { .. } => "environment_mismatch",
            Self::NoEnvironmentInSchema => "no_environment_in_schema",
            Self::MigrationDirty { .. } => "migration_dirty",
            Self::UnknownMigrationVersion { .. } => "unknown_migration_version",
            Self::InvalidMigrationTimestamp { .. } => "invalid_migration_timestamp",
            Self::PendingMigrations { .. } => "pending_migrations",
            Self::Database(_) => "database",
        }
    }

    /// Attach the model and column to a decode error raised by the driver.
    #[doc(hidden)]
    #[must_use]
    pub fn in_column(self, model: &'static str, column: &str) -> Self {
        match self {
            Self::Decode { message, .. } => Self::Decode {
                model,
                column: column.to_string(),
                message,
            },
            other => other,
        }
    }

    pub(crate) fn decode(index: usize, message: impl Into<String>) -> Self {
        Self::Decode {
            model: "",
            column: format!("#{index}"),
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Warning(w) => write!(f, "[loco_orm::Warning] {w}"),
            Self::NotFound { model, lookup: None } => write!(f, "Couldn't find {model}"),
            // Rails' `RecordNotFound#message` of `find`.
            Self::NotFound { model, lookup: Some(lookup) } => {
                let KeyLookup { columns, ids, found, conditions } = &**lookup;
                let after = conditions.as_ref().map_or_else(String::new, |c| format!(" {c}"));
                let column = match columns.as_slice() {
                    [one] => (*one).to_owned(),
                    many => format!(
                        "[{}]",
                        many.iter().map(|c| format!("{c:?}")).collect::<Vec<_>>().join(", ")
                    ),
                };
                match ids.as_slice() {
                    [] => match conditions {
                        // Rails' `find_by!` / `first!` / `take!` / `sole`.
                        Some(c) => write!(f, "Couldn't find {model} with {c}"),
                        None => write!(f, "Couldn't find {model}"),
                    },
                    [id] => write!(f, "Couldn't find {model} with '{column}'={id}{after}"),
                    many => write!(
                        f,
                        "Couldn't find all {} with '{column}': ({}){after} (found {found} results, but was looking for {}).",
                        pluralize(model),
                        many.join(", "),
                        many.len()
                    ),
                }
            }
            Self::MultipleRows { model } => write!(f, "Wanted only one {model}"),
            // Rails: `Attempted to #{attempted_action} a stale object: #{record.class.name}.`
            Self::Stale { model, action, .. } => write!(f, "Attempted to {action} a stale object: {model}."),
            Self::TableNotSpecified { class } => write!(f, "{class} has no table configured. Set one with {class}.table_name="),
            // Rails' `RecordNotSaved`; a halted destroy has no key here (`RecordNotDestroyed` names it).
            Self::Aborted {
                operation: Op::Create | Op::Update,
                ..
            } => f.write_str("Failed to save the record"),
            Self::Aborted { model, operation } => {
                write!(f, "{model}: a before hook stopped the {operation:?}")
            }
            Self::ReplaceNotSaved { association } => write!(
                f,
                "Failed to replace {association} because one or more of the new records could not be saved."
            ),
            Self::HasOneNotSaved {
                association,
                existing: false,
            } => write!(f, "Failed to save the new associated {association}."),
            Self::HasOneNotSaved {
                association,
                existing: true,
            } => write!(
                f,
                "Failed to remove the existing associated {association}. The record failed to save after its foreign key was set to nil."
            ),
            Self::NotDestroyed { model, key } => write!(f, "Failed to destroy {model} with {key}"),
            Self::Validation(errors) => write!(f, "Validation failed: {}", errors.full_messages().join(", ")),
            Self::StrictValidation { message, .. } => f.write_str(message),
            Self::Decode {
                model,
                column,
                message,
            } => {
                write!(f, "cannot decode {model}.{column}: {message}")
            }
            Self::UniqueViolation(v) => write!(f, "unique violation: {}", v.message),
            Self::ForeignKeyViolation(v) => write!(f, "foreign key violation: {}", v.message),
            Self::NotNullViolation(v) => write!(f, "not-null violation: {}", v.message),
            Self::CheckViolation(v) => write!(f, "check violation: {}", v.message),
            Self::ExclusionViolation(v) => write!(f, "exclusion violation: {}", v.message),
            Self::ValueOutOfRange { message, .. } => write!(f, "value out of range: {message}"),
            Self::ValueTooLong { message, .. } => write!(f, "value too long: {message}"),
            Self::Deadlock => f.write_str("deadlock detected"),
            Self::SerializationFailure => f.write_str("serialization failure"),
            Self::LockTimeout => f.write_str("lock timeout"),
            Self::StatementTimeout { by } => write!(f, "statement timeout ({by:?})"),
            Self::TransactionAborted => f.write_str("transaction is aborted"),
            Self::ReadOnly { sql } if sql.is_empty() => f.write_str("connection is read-only"),
            Self::ReadOnly { sql } => write!(f, "Write query attempted while in readonly mode: {sql}"),
            Self::Suppressed { model } => write!(f, "{model}: saving is suppressed"),
            Self::MissingAttribute { model, column } => {
                write!(f, "missing attribute '{column}' for {model}")
            }
            Self::TransactionIsolation(reason) => write!(f, "transaction isolation: {reason}"),
            Self::DeprecatedAssociation(used) => f.write_str(&used.message()),
            Self::IrreversibleOrder { model } => write!(
                f,
                "Relation has no order values, and {model} has no order columns to use as a default. Set at least one of `implicit_order_column`, or `primary_key` on the model when no `order `is specified on the relation."
            ),
            Self::IrreversibleOrderText { order } => {
                write!(f, "Order {order:?} cannot be reversed automatically")
            }
            Self::AsynchronousQueryInsideTransaction => {
                f.write_str("Asynchronous queries are not allowed inside transactions")
            }
            Self::StrictLoading {
                model,
                association,
                target,
            } => f.write_str(&strict_loading_message(model, association, target)),
            Self::RolledBack => f.write_str("marked rollback-only: rolled back, not committed"),
            Self::ConnectionLost { phase } => write!(f, "connection lost ({phase:?})"),
            Self::NoDatabase { name } => write!(
                f,
                "Database not found: {name}. Available database configurations can be found in config/<env>.yaml.\n\nTo resolve this error:\n\n- Create the database by running:\n\n    cargo loco db create\n\n- Verify that the database URL in config/<env>.yaml names the right database.\n"
            ),
            Self::PoolTimeout { timeout, waited } => write!(
                f,
                "could not obtain a connection from the pool within {:.3} seconds (waited {:.3} seconds); all pooled connections were in use",
                timeout.as_secs_f64(),
                waited.as_secs_f64()
            ),
            Self::ExclusiveConnectionTimeout { timeout } => write!(
                f,
                "could not obtain ownership of all database connections in {} seconds",
                timeout.as_secs_f64()
            ),
            Self::PoolClosed => f.write_str("the pool is closed"),
            Self::AsyncCanceled => f.write_str("the asynchronous query was canceled"),
            Self::Configuration(message) => write!(f, "configuration: {message}"),
            Self::ConnectionNotDefined {
                connection_name,
                shard,
                role,
            } => write!(f, "configuration: {}", Self::connection_not_defined_text(connection_name, shard, role)),
            Self::Io { path, message, .. } => write!(f, "io: {path}: {message}"),
            Self::TooManyRecords {
                relation,
                limit,
                given,
            } => write!(
                f,
                "Maximum {limit} records are allowed in `{relation}`. Got {given} records instead."
            ),
            Self::DeleteRestricted { relation } => {
                write!(f, "Cannot delete record because of dependent {relation}")
            }
            Self::NestedNotFound {
                model,
                id,
                owner,
                owner_id,
                ..
            } => write!(f, "Couldn't find {model} with ID={id} for {owner} with ID={owner_id}"),
            Self::InvalidSignature(reason) => f.write_str(reason),
            Self::UnknownPrimaryKey { model, table } => {
                write!(f, "Unknown primary key for table {table} in model {model}.")
            }
            Self::MultiparameterAssignment(errors) => write!(f, "{errors}"),
            Self::UnknownAttribute { model, name } => {
                write!(f, "unknown attribute '{name}' for {model}.")
            }
            Self::NoMethod { model, name } => {
                write!(f, "undefined method '{name}' for an instance of {model}")
            }
            Self::UnfilteredWrite { operation } => write!(
                f,
                "{operation} on a query with no filter would write every row; call .all_rows() to mean it"
            ),
            Self::Unsupported { feature, dialect } => {
                write!(f, "{feature} is not supported on {dialect:?}")
            }
            Self::Irreversible { version, operation } => {
                write!(f, "migration {version} cannot be reversed: {operation}")
            }
            Self::MigrationLocked => f.write_str("another process holds the migration lock"),
            Self::ConcurrentMigration => {
                f.write_str("\n\nFailed to release advisory lock\n\n")
            }
            Self::ProtectedEnvironment { environment } => write!(
                f,
                "You are attempting to run a destructive action against your '{environment}' database"
            ),
            Self::EnvironmentMismatch { current, stored } => write!(
                f,
                "You are attempting to modify a database that was last run in `{stored}` environment; you are running in `{current}`"
            ),
            Self::NoEnvironmentInSchema => f.write_str(
                "Environment data not found in the schema; store the environment with `InternalMetadata::record_environment`",
            ),
            Self::MigrationDirty {
                version,
                completed_operations,
            } => write!(
                f,
                "migration {version} stopped after {completed_operations} operations"
            ),
            Self::UnknownMigrationVersion { version } => {
                write!(f, "no migration with version number {version}")
            }
            Self::InvalidMigrationTimestamp {
                version,
                name,
                limit,
            } => write!(
                f,
                "Invalid timestamp {version} for migration file: {name}. Timestamp must be in \
                 form YYYYMMDDHHMMSS, and less than {limit}."
            ),
            Self::PendingMigrations { versions } => {
                f.write_str("migrations are pending; run them before continuing:")?;
                for version in versions {
                    write!(f, " {version}")?;
                }
                Ok(())
            }
            Self::Database(e) => write!(f, "database error: {}", e.message),
        }
    }
}

impl std::error::Error for Error {}

// ---- message text helpers (re-exported by `messages`; they live here so `error` stays the lowest layer)

/// `"price_estimate"` / `"PriceEstimate"` as Rails' `humanize`: `"Price estimate"`; a trailing
/// `_id` is dropped (`author_id` is `Author`).
#[must_use]
pub fn humanize(name: &str) -> String {
    let mut words = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch == '_' {
            words.push(' ');
            prev_lower = false;
        } else if ch.is_uppercase() && prev_lower {
            words.push(' ');
            words.extend(ch.to_lowercase());
            prev_lower = false;
        } else {
            words.extend(ch.to_lowercase());
            prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
        }
    }
    let words = words.trim();
    let words = words.strip_suffix(" id").unwrap_or(words);
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// Replace `%{attribute}`, `%{count}` and `%{value}` in a message (Rails' I18n interpolation of
/// the options `generate_message` passes). A name with no value is left as written.
#[must_use]
pub fn interpolate(
    text: &str,
    attribute: Option<&str>,
    count: Option<&str>,
    value: Option<&str>,
) -> String {
    let mut out = text.to_owned();
    for (key, with) in [("attribute", attribute), ("count", count), ("value", value)] {
        if let Some(with) = with {
            out = out.replace(&format!("%{{{key}}}"), with);
        }
    }
    out
}

pub(crate) mod fx {
    //! Internal non-cryptographic hashing (kept under `error`, the one module every layer may use).
    //!
    //! A small non-cryptographic hasher (the Firefox/rustc "Fx" hash) for the crate's internal
    //! maps keyed by ids and small values: SipHash's flood resistance costs more than the
    //! lookup it protects when the keys are the caller's own row ids.

    use std::collections::{HashMap, HashSet};
    use std::hash::{BuildHasherDefault, Hasher};

    const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

    /// The Fx hasher.
    #[derive(Default, Clone, Copy)]
    pub(crate) struct FxHasher {
        hash: u64,
    }

    impl FxHasher {
        #[inline]
        fn add(&mut self, word: u64) {
            self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(SEED);
        }
    }

    impl Hasher for FxHasher {
        #[inline]
        fn write(&mut self, bytes: &[u8]) {
            let (chunks, rest) = bytes.as_chunks::<8>();
            for chunk in chunks {
                self.add(u64::from_le_bytes(*chunk));
            }
            if !rest.is_empty() {
                let mut word = [0u8; 8];
                word[..rest.len()].copy_from_slice(rest);
                self.add(u64::from_le_bytes(word));
            }
        }
        #[inline]
        fn write_u8(&mut self, n: u8) {
            self.add(u64::from(n));
        }
        #[inline]
        fn write_u16(&mut self, n: u16) {
            self.add(u64::from(n));
        }
        #[inline]
        fn write_u32(&mut self, n: u32) {
            self.add(u64::from(n));
        }
        #[inline]
        fn write_u64(&mut self, n: u64) {
            self.add(n);
        }
        #[inline]
        fn write_usize(&mut self, n: usize) {
            self.add(n as u64);
        }
        #[inline]
        fn finish(&self) -> u64 {
            self.hash
        }
    }

    /// `HashMap` with the Fx hasher.
    pub(crate) type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
    /// `HashSet` with the Fx hasher.
    pub(crate) type FxHashSet<T> = HashSet<T, BuildHasherDefault<FxHasher>>;
}

/// `"MercedesCar".pluralize` (D249): Active Support's English plural rules, newest first
/// (irregulars, then the defaults down to `$` -> `s`), and its uncountable words.
pub(crate) fn pluralize(word: &str) -> String {
    let lower = word.to_ascii_lowercase();
    let len = word.len();
    let ends = |suffix: &str| lower.ends_with(suffix);
    let whole = |text: &str| lower == text;
    // `\b(?:equipment|information|..)\Z`: a whole word at the end, after a non-word character.
    for uncountable in [
        "equipment",
        "information",
        "rice",
        "money",
        "species",
        "series",
        "fish",
        "sheep",
        "jeans",
        "police",
    ] {
        if lower.ends_with(uncountable) {
            let before = lower[..len - uncountable.len()].chars().next_back();
            if before.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_')) {
                return word.to_owned();
            }
        }
    }
    // `with` replaces the last `cut` bytes of the word.
    let with = |cut: usize, tail: &str| format!("{}{tail}", &word[..len - cut]);
    // The irregulars, newest first: `(p)erson$` -> `\1eople`, and the plural itself stays.
    for (singular, plural) in [
        ("zombie", "zombies"),
        ("move", "moves"),
        ("sex", "sexes"),
        ("child", "children"),
        ("man", "men"),
        ("person", "people"),
    ] {
        for form in [plural, singular] {
            if ends(form) {
                return format!(
                    "{}{}{}",
                    &word[..len - form.len()],
                    &word[len - form.len()..=len - form.len()],
                    &plural[1..]
                );
            }
        }
    }
    if ends("quiz") {
        return with(0, "zes");
    }
    if whole("oxen") {
        return with(2, "");
    }
    if whole("ox") {
        return with(0, "en");
    }
    if whole("mice") || whole("lice") {
        return word.to_owned();
    }
    if whole("mouse") || whole("louse") {
        return with(4, "ice");
    }
    for stem in ["matr", "vert", "ind"] {
        for tail in ["ix", "ex"] {
            if ends(&format!("{stem}{tail}")) {
                return with(2, "ices");
            }
        }
    }
    if ["x", "ch", "ss", "sh"].iter().any(|t| ends(t)) {
        return with(0, "es");
    }
    if lower.ends_with('y')
        && len >= 2
        && (!matches!(
            lower.as_bytes()[len - 2],
            b'a' | b'e' | b'i' | b'o' | b'u' | b'y'
        ) || ends("quy"))
    {
        return with(1, "ies");
    }
    if ends("hive") {
        return with(0, "s");
    }
    if ends("fe") && len >= 3 && lower.as_bytes()[len - 3] != b'f' {
        return with(2, "ves");
    }
    if (ends("lf") || ends("rf")) && len >= 2 {
        return with(1, "ves");
    }
    if ends("sis") {
        return with(3, "ses");
    }
    if ends("ta") || ends("ia") {
        return word.to_owned();
    }
    if ends("tum") || ends("ium") {
        return with(2, "a");
    }
    if ends("buffalo") || ends("tomato") {
        return with(0, "es");
    }
    if ends("bus") {
        return with(1, "ses");
    }
    if ends("alias") || ends("status") {
        return with(0, "es");
    }
    if ends("octopi") || ends("viri") {
        return word.to_owned();
    }
    if ends("octopus") || ends("virus") {
        return with(2, "i");
    }
    if whole("axis") || whole("testis") {
        return with(2, "es");
    }
    if ends("s") {
        return word.to_owned();
    }
    with(0, "s")
}

#[cfg(test)]
mod pluralize_tests {
    use super::pluralize;

    #[test]
    fn follows_active_support_defaults() {
        for (word, plural) in [
            ("MercedesCar", "MercedesCars"),
            ("Index", "Indices"),
            ("Person", "People"),
            ("Child", "Children"),
            ("Salesperson", "Salespeople"),
            ("Woman", "Women"),
            ("Box", "Boxes"),
            ("Category", "Categories"),
            ("Day", "Days"),
            ("Quiz", "Quizzes"),
            ("Matrix", "Matrices"),
            ("Mouse", "Mice"),
            ("Ox", "Oxen"),
            ("Wolf", "Wolves"),
            ("Knife", "Knives"),
            ("Status", "Statuses"),
            ("Analysis", "Analyses"),
            ("Bus", "Buses"),
            ("Tomato", "Tomatoes"),
            ("Datum", "Data"),
            ("Octopus", "Octopi"),
            ("Move", "Moves"),
            ("Sex", "Sexes"),
            ("Series", "Series"),
            ("Sheep", "Sheep"),
            ("Money", "Money"),
            ("Post", "Posts"),
            ("Comments", "Comments"),
        ] {
            assert_eq!(pluralize(word), plural, "{word}");
        }
    }
}

/// One warning a statement raised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// `WARNING` (or `NOTICE` for the informational level, which no action sees).
    pub level: String,
    /// The server's message.
    pub message: String,
    /// The class-level SQLSTATE: `01000` for a `WARNING`, `00000` for a `NOTICE`. sqlx 0.9.1
    /// does not expose the notice's own code, so a subclass such as `01P01` reads as `01000`.
    pub sqlstate: String,
    /// The statement that raised it.
    pub sql: String,
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.sqlstate)
    }
}

impl std::error::Error for Warning {}

/// An error assigning one multiparameter attribute (Rails `AttributeAssignmentError`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssignmentError {
    /// The attribute the parts were for.
    pub attribute: String,
    /// What went wrong.
    pub message: String,
}

/// The errors of one assignment (Rails `MultiparameterAssignmentErrors`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiparameterErrors(pub Vec<AssignmentError>);

impl fmt::Display for MultiparameterErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let described: Vec<String> = self
            .0
            .iter()
            .map(|e| format!("error on assignment to {} ({})", e.attribute, e.message))
            .collect();
        write!(
            f,
            "{} error(s) on assignment of multiparameter attributes [{}]",
            self.0.len(),
            described.join(",")
        )
    }
}

impl std::error::Error for MultiparameterErrors {}

/// The text of Rails' `StrictLoadingViolationError`, for the error and for the log a `:log` action writes (D2807).
pub(crate) fn strict_loading_message(model: &str, association: &str, target: &str) -> String {
    format!(
        "`{model}` is marked for strict_loading. The {target} association named `:{association}` cannot be lazily loaded."
    )
}

/// Which bulk write a [`Deprecation`] is about (Rails' `insert_all`, `insert_all!`, `upsert_all`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulkMethod {
    /// `insert_all`.
    InsertAll,
    /// `insert_all!`.
    InsertAllBang,
    /// `upsert_all`.
    UpsertAll,
}

/// What `ActiveRecord.deprecator` reports: a use that still works but that Rails is removing (not the deprecated-association
/// channel, which is [`Error::DeprecatedAssociation`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deprecation {
    /// A bulk write through a collection whose target holds unsaved records (they are kept; Rails reset the target before).
    BulkWriteWithUnpersisted {
        /// The model of the collection's rows.
        model: &'static str,
        /// The bulk write.
        method: BulkMethod,
        /// How many unsaved records the target held.
        unpersisted: usize,
    },
}

impl Deprecation {
    /// Rails' text.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::BulkWriteWithUnpersisted {
                model,
                method,
                unpersisted,
            } => {
                let name = match method {
                    BulkMethod::InsertAll => "insert_all",
                    BulkMethod::InsertAllBang => "insert_all!",
                    BulkMethod::UpsertAll => "upsert_all",
                };
                format!(
                    "Using {name} on a {model} association with {unpersisted} unpersisted record(s) in the target is deprecated: the unpersisted records are now kept in the target instead of being discarded."
                )
            }
        }
    }
}
