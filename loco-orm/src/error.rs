//! The one error type.

use std::borrow::Cow;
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

/// Who raised a statement timeout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TimeoutSource {
    /// The database server cancelled the statement.
    Server,
    /// The client gave up waiting.
    Client,
    /// SQLite: another connection kept the database locked for the whole `busy_timeout`.
    DatabaseLocked {
        /// How long the statement waited for the lock.
        waited: std::time::Duration,
    },
}

/// Why a new connection to the database server could not be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConnectReason {
    /// Nothing listens at the address: the server is down, or the host or port is wrong.
    Refused,
    /// The host was not found, or there is no way to it on the network.
    Unreachable,
    /// The connection broke before the login finished.
    Interrupted,
    /// No answer before the time to wait for a connection ran out.
    TimedOut,
    /// The server refused the login: user, password, or `pg_hba.conf`.
    Authentication,
    /// The server has no database of this name.
    UnknownDatabase,
    /// The encrypted connection could not be set up.
    Tls,
    /// The server has no connection left to give (`max_connections`).
    TooManyClients,
    /// The server is starting up, shutting down, or recovering.
    NotReady,
}

impl ConnectReason {
    /// Whether the same connection can succeed a moment later, with nothing changed in the
    /// configuration.
    #[must_use]
    pub const fn is_transient(self) -> bool {
        matches!(
            self,
            Self::Refused
                | Self::Unreachable
                | Self::Interrupted
                | Self::TimedOut
                | Self::TooManyClients
                | Self::NotReady
        )
    }

    /// Whether a server that is there will take the connection in a moment: a checkout tries again.
    /// One that is not there at all fails the checkout at once.
    pub(crate) const fn passes_by_itself(self) -> bool {
        matches!(
            self,
            Self::Interrupted | Self::TimedOut | Self::TooManyClients | Self::NotReady
        )
    }

    const fn check(self) -> &'static str {
        match self {
            Self::Refused => {
                "Check that the server is running and that the host and port in the database URL are right"
            }
            Self::Unreachable => {
                "Check the host name in the database URL and the network between here and the server"
            }
            Self::Interrupted => {
                "Check the server's log, and that the address is the database's and not another service's"
            }
            Self::TimedOut => {
                "Check that the server is running, that no firewall drops the connection, and that the connect timeout is long enough"
            }
            Self::Authentication => {
                "Check the user and password in the database URL, and the server's pg_hba.conf"
            }
            Self::UnknownDatabase => {
                "Check the database name in the database URL, or create the database"
            }
            Self::Tls => "Check `sslmode` in the database URL and the server's certificate",
            Self::TooManyClients => {
                "Lower the pool size of the applications that use this server, or raise its max_connections"
            }
            Self::NotReady => "Wait until the server has finished starting, or check its log",
        }
    }
}

/// A connection that could not be opened: where to, and why. It never holds the password.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ConnectFailure {
    /// What went wrong.
    pub reason: ConnectReason,
    /// The server's host name or address, or the directory of its Unix socket.
    pub host: String,
    /// The server's port.
    pub port: u16,
    /// The database asked for.
    pub database: String,
    /// What the server or the operating system said.
    pub message: String,
}

impl fmt::Display for ConnectFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "could not connect to database \"{}\" at {}:{}: {}. {}.",
            self.database,
            self.host,
            self.port,
            self.message,
            self.reason.check()
        )
    }
}

/// What a filtered value shows as (Rails `[FILTERED]`).
pub const MASK: &str = "[FILTERED]";

type ValueMask = std::sync::Arc<dyn Fn(&str) -> bool + Send + Sync>;

static VALUE_MASK: std::sync::RwLock<Option<ValueMask>> = std::sync::RwLock::new(None);

/// Install (or clear) the predicate saying which columns' values the log and an error hide:
/// `filter` sets it from the process-wide default filters, so nothing here imports upward.
#[doc(hidden)]
pub fn set_bind_mask(mask: Option<ValueMask>) {
    *VALUE_MASK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = mask;
    bind_mask_changed();
}

/// Counts the lists of hidden columns there have been.
static HIDDEN_LIST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// To be called when the predicate given to [`set_bind_mask`] answers differently from now on.
#[doc(hidden)]
pub fn bind_mask_changed() {
    HIDDEN_LIST.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// Which list of hidden columns is in force: what is worked out from it is good for as long as
/// this stays the same.
pub(crate) fn hidden_list() -> u64 {
    HIDDEN_LIST.load(std::sync::atomic::Ordering::SeqCst)
}

/// Takes the values known to be secret out of a text; `None` when it holds none.
type TextMask = fn(&str) -> Option<String>;

static TEXT_MASK: std::sync::RwLock<Option<TextMask>> = std::sync::RwLock::new(None);

/// Install what knows secret values as they are, such as those of the running request. A statement
/// goes through it before its literals are looked for: a value with a quote in it, written into raw
/// SQL, would otherwise end its literal early.
#[doc(hidden)]
pub fn set_text_mask(mask: Option<TextMask>) {
    *TEXT_MASK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = mask;
}

/// `text` without the values known to be secret; `None` when it holds none.
pub(crate) fn without_secrets(text: &str) -> Option<String> {
    let mask = *TEXT_MASK
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    mask.and_then(|mask| mask(text))
}

#[cfg(test)]
thread_local! {
    /// The mask of one test, in place of the one the process has.
    pub(crate) static TEST_MASK: std::cell::RefCell<Option<ValueMask>> = const { std::cell::RefCell::new(None) };
}

fn value_mask() -> Option<ValueMask> {
    #[cfg(test)]
    if let Some(mask) = TEST_MASK.with_borrow(Clone::clone) {
        return Some(mask);
    }
    VALUE_MASK
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Whether the values of `column` are hidden.
pub(crate) fn hides_values_of(column: &str) -> bool {
    value_mask().is_some_and(|mask| mask(column))
}

/// Whether any column's values are hidden.
pub(crate) fn hiding_is_on() -> bool {
    value_mask().is_some()
}

/// `message` with what stands between quotes hidden, except what `keep` answers `true` for.
pub(crate) fn without_quoted(message: &str, keep: impl Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(message.len());
    let mut rest = message;
    while let Some(at) = rest.find(['"', '\'', '`']) {
        let quote = &rest[at..=at];
        // To the last quote of the kind, so a value that holds one is hidden whole; a message with
        // several quoted parts is cut at the nearest one when that part may stay.
        let after = &rest[at + 1..];
        let Some(end) = after.find(quote) else {
            break;
        };
        out.push_str(&rest[..=at]);
        if keep(&after[..end]) {
            out.push_str(&after[..=end]);
            rest = &after[end + 1..];
        } else {
            let last = after.rfind(quote).unwrap_or(end);
            out.push_str(MASK);
            out.push_str(quote);
            rest = &after[last + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// When the connection was lost.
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
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Violation {
    /// Constraint name, when the database reports one.
    pub constraint: Option<String>,
    /// Table name, when the database reports one.
    pub table: Option<String>,
    /// Column name, when the database reports one.
    pub column: Option<String>,
    /// The database's own message.
    pub message: String,
    /// The pool the statement ran on; see [`Error::connection_pool`].
    pub connection_pool: Option<u64>,
}

/// Without the pool, whose number is an address and means nothing in a log.
impl fmt::Debug for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Violation")
            .field("constraint", &self.constraint)
            .field("table", &self.table)
            .field("column", &self.column)
            .field("message", &self.message)
            .finish_non_exhaustive()
    }
}

/// The pool an error of the pool itself names ([`Error::connection_pool`]). `Debug` leaves the number out: it is an
/// address and means nothing in a log.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct NamedPool(pub(crate) Option<u64>);

impl fmt::Debug for NamedPool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_some() { "known" } else { "unknown" })
    }
}

/// An error the database returned that has no dedicated variant.
#[derive(Clone, PartialEq, Eq)]
pub struct DatabaseError {
    /// SQLSTATE (PostgreSQL) or extended result code (SQLite), as text.
    pub code: Option<String>,
    /// The database's own message.
    pub message: String,
    /// The dialect that produced it.
    pub dialect: Dialect,
    /// The statement that was running when it failed (Rails `StatementInvalid#sql`); `None`
    /// for an error no statement caused (a connect, a pool). Its literals show as `[FILTERED]`
    /// where the values of any column are hidden.
    pub statement: Option<std::sync::Arc<str>>,
    /// The pool the statement ran on (Rails `StatementInvalid#connection_pool`, compared with the
    /// pool of a model's database: [`Db::pool_id`](crate::Db::pool_id)); `None` when no pool is
    /// known (a connect, a migration reading the catalog).
    pub connection_pool: Option<u64>,
    /// See [`binds`](Self::binds).
    pub(crate) binds: Option<std::sync::Arc<SentBinds>>,
}

/// The values of a statement that failed. They are user data: nothing prints them.
#[derive(Clone)]
pub struct SentBinds(pub(crate) Vec<crate::types::Value>);

impl fmt::Debug for SentBinds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} values", self.0.len())
    }
}

/// Two errors are the same whatever values were sent: a `NaN` is not equal to itself.
impl PartialEq for SentBinds {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for SentBinds {}

impl DatabaseError {
    /// An error with a message and no code, statement or pool.
    #[must_use]
    pub fn new(dialect: Dialect, message: impl Into<String>) -> Self {
        Self {
            code: None,
            message: message.into(),
            dialect,
            statement: None,
            connection_pool: None,
            binds: None,
        }
    }

    /// The values sent with [`statement`](Self::statement), one per placeholder, as they were (Rails
    /// `StatementInvalid#binds`): those of hidden columns too, so do not log them. `Display` and `Debug` leave them
    /// out. `None` for an error without a statement, and on SQLite for a statement that sent more than 100 values or
    /// a text longer than 4 KiB: its driver takes the values, and a copy of so many would slow every such write.
    #[must_use]
    pub fn binds(&self) -> Option<&[crate::types::Value]> {
        self.binds.as_ref().map(|sent| sent.0.as_slice())
    }

    /// What to write instead, when PostgreSQL refused the type of a bound value. The driver sends each value with the
    /// type it has in Rust; Rails sends it untyped, and a number compared with a text column finds nothing.
    fn advice(&self) -> Option<&'static str> {
        let typed = match self.code.as_deref()? {
            "42883" => self.message.starts_with("operator does not exist"),
            "42804" => self.message.contains("but expression is of type"),
            _ => false,
        };
        let bound = self.binds().is_some_and(|binds| !binds.is_empty());
        (typed && bound && self.dialect == Dialect::Postgres).then_some(
            "A bound value has the type it has in Rust: bind one of the column's type, or cast it in the SQL, as in \
             `CAST(? AS text)`",
        )
    }

    /// With the values of the statement that failed.
    pub(crate) fn sent_with(&mut self, values: impl Iterator<Item = crate::types::Value>) {
        self.binds = Some(std::sync::Arc::new(SentBinds(values.collect())));
    }
}

/// Without the pool, whose number is an address and means nothing in a log, and without the values sent.
impl fmt::Debug for DatabaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseError")
            .field("code", &self.code)
            .field("message", &self.message)
            .field("dialect", &self.dialect)
            .field("statement", &self.statement)
            .finish_non_exhaustive()
    }
}

/// Something a validation error is recorded on: a typed column constant. Every
/// `Column` is one; nothing else is.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a column constant",
    note = "pass a typed column such as `Article::title`, not a string"
)]
#[doc(hidden)]
pub trait ErrorKey {
    /// The name the error is filed under.
    fn error_key(self) -> &'static str;
}

/// Why a validation rule failed: Rails' error `type` (`errors.add(:title, :blank)`).
/// The default is `Invalid`, the type Rails gives an error added without one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ErrorKind {
    /// `presence`: nil, empty or blank.
    Blank,
    /// Nil or empty (Rails `:empty`, which no built-in rule files).
    Empty,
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
    /// `#[has_secure_password]`: a password of more than 72 bytes (Rails `:password_too_long`).
    PasswordTooLong,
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
    #[default]
    Invalid,
    /// `confirmation`, `#[has_secure_password]`: a confirmation that differs from the attribute it confirms.
    Confirmation {
        /// The name of the attribute, as the message shows it (`Password`).
        attribute: String,
    },
    /// `uniqueness`: another row has the value.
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
    /// A type of the app's own (Rails `errors.add(:name, :not_enough)`). Its text comes from a message
    /// catalog ([`Messages`](crate::messages::Messages)) or from the message given with the error.
    Named(&'static str),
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
            Self::Empty => "empty",
            Self::Present => "present",
            Self::Accepted => "accepted",
            Self::TooShort { .. } => "too_short",
            Self::TooLong { .. } => "too_long",
            Self::PasswordTooLong => "password_too_long",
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
            Self::Confirmation { .. } => "confirmation",
            Self::Taken => "taken",
            // Rails files a required belongs_to as `errors.add(name, :blank, message: :required)`
            // (associations/builder/belongs_to.rb): the type is `blank`, only the text is "must exist".
            Self::Blank | Self::Required => "blank",
            Self::NotANumber { .. } => "not_a_number",
            Self::Restricted { many: true, .. } => "restrict_dependent_destroy.has_many",
            Self::Restricted { many: false, .. } => "restrict_dependent_destroy.has_one",
            Self::Named(code) => code,
            Self::Custom => "custom",
        }
    }

    /// Rails' default English message for the kind.
    #[must_use]
    pub fn message(&self) -> String {
        self.text().into_owned()
    }

    /// [`message`](Self::message), which most kinds have ready.
    fn text(&self) -> Cow<'static, str> {
        match self {
            Self::Blank => "can't be blank".into(),
            Self::Empty => "can't be empty".into(),
            Self::Present => "must be blank".into(),
            Self::Accepted => "must be accepted".into(),
            Self::TooShort { count } => characters("is too short (minimum is", *count).into(),
            Self::TooLong { count } => characters("is too long (maximum is", *count).into(),
            Self::PasswordTooLong => "is too long".into(),
            Self::WrongLength { count } => {
                characters("is the wrong length (should be", *count).into()
            }
            Self::In { count } => format!("must be in {count}").into(),
            Self::GreaterThanOrEqualTo { count } => {
                format!("must be greater than or equal to {count}").into()
            }
            Self::LessThanOrEqualTo { count } => {
                format!("must be less than or equal to {count}").into()
            }
            Self::GreaterThan { count } => format!("must be greater than {count}").into(),
            Self::LessThan { count } => format!("must be less than {count}").into(),
            Self::EqualTo { count } => format!("must be equal to {count}").into(),
            Self::OtherThan { count } => format!("must be other than {count}").into(),
            Self::Odd => "must be odd".into(),
            Self::Even => "must be even".into(),
            Self::NotAnInteger => "must be an integer".into(),
            Self::Inclusion => "is not included in the list".into(),
            Self::Exclusion => "is reserved".into(),
            Self::Invalid => "is invalid".into(),
            Self::Confirmation { attribute } => format!("doesn't match {attribute}").into(),
            Self::Taken => "has already been taken".into(),
            Self::Required => "must exist".into(),
            Self::NotANumber { .. } => "is not a number".into(),
            Self::Restricted { relation, many } => {
                Self::restricted_text(&humanize(relation).to_lowercase(), *many).into()
            }
            // What I18n answers for a key no catalog has.
            Self::Named(code) => format!("Translation missing: en.errors.messages.{code}").into(),
            Self::Custom => "".into(),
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

mod scope;
pub(crate) use scope::app_frames;
pub use scope::{on_unseen_scope_error, ScopeError};
mod entry;
mod validation;
pub use entry::{ErrorFilter, ValidationError};
pub use validation::ValidationErrors;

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
    /// The builder (`build_tire`).
    Build,
    /// The ids reader (`tire_ids`).
    Ids,
    /// The ids writer (`tire_ids=`).
    SetIds,
    /// The nested-attributes writer (`tires_attributes=`).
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
    /// The line of the program that ran the statement or called the method (Rails `payload[:location]`). `None`
    /// when no line is known: the first time a `through` over a deprecated association is loaded or written.
    pub location: Option<&'static std::panic::Location<'static>>,
}

/// The singular of an association name, for the `..._ids` method names: `tires` is `tire`,
/// `categories` is `category`.
/// `<lead> <count> character[s])`: the length kinds' message.
fn characters(lead: &str, count: usize) -> String {
    format!(
        "{lead} {count} character{})",
        if count == 1 { "" } else { "s" }
    )
}

fn singular(name: &str) -> String {
    name.strip_suffix("ies").map_or_else(
        || name.strip_suffix('s').unwrap_or(name).to_owned(),
        |stem| format!("{stem}y"),
    )
}

impl AssociationUse {
    /// Rails' report message: `The association Car#deprecated_tires is deprecated, the method deprecated_tires was
    /// invoked (src/models/car.rs:12)`.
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
        let at = self
            .location
            .map_or_else(String::new, |at| format!(" ({}:{})", at.file(), at.line()));
        format!(
            "The association {}#{} is deprecated, {why}{at}",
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
    pub const fn len(&self) -> usize {
        self.items.len() - self.next
    }

    /// True when the column has no message.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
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

/// The query an [`Error::MultipleRows`] is about, read with [`Error::relation`].
#[derive(Clone, Default)]
pub struct Asked(Option<Box<(std::any::TypeId, crate::ast::SelectAst)>>);

impl Asked {
    pub(crate) fn new<M: 'static>(ast: crate::ast::SelectAst) -> Self {
        Self(Some(Box::new((std::any::TypeId::of::<M>(), ast))))
    }

    fn of<M: crate::model::Model>(&self) -> Option<crate::Query<M>> {
        let (model, ast) = self.0.as_deref()?;
        (*model == std::any::TypeId::of::<M>()).then(|| crate::Query::from_ast(ast.clone()))
    }
}

/// Its values may be secrets.
impl fmt::Debug for Asked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("..")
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
        /// ids); `None` for the finders whose message names nothing more.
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
    /// A deprecated association was used while the mode is `Raise`.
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
    /// (Rails `ActiveRecord::StrictLoadingViolationError`). No statement was sent.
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
        /// The query: [`Error::relation`].
        query: Asked,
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
        /// Why that record could not be saved (Rails `error.record.errors`); [`Error::validation`] answers it too.
        errors: Box<ValidationErrors>,
    },
    /// A row was to be created through a relation of an owner that is not saved, so there is no key
    /// to link it to (Rails `RecordNotSaved`, `You cannot call create unless the parent is saved`).
    /// No statement was sent. Labelled `aborted`.
    OwnerNotSaved {
        /// The owner's model.
        model: &'static str,
        /// The association.
        association: &'static str,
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
    /// A rule declared `strict = MyError` failed (Rails `strict: MyError`).
    StrictCustom {
        /// What `MyError` made of the full message: `error.downcast_ref::<MyError>()`.
        error: std::sync::Arc<dyn std::error::Error + Send + Sync>,
        /// Every failure, the strict one marked ([`ValidationErrors::strict_failure`]).
        errors: Box<ValidationErrors>,
    },
    /// An error that is not the database's, from a callback or a block that answers this type
    /// ([`Error::other`]): `error.downcast_ref::<MyError>()`. Labelled `other`.
    Other(std::sync::Arc<dyn std::error::Error + Send + Sync>),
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
    UniqueViolation(Box<Violation>),
    /// Foreign-key violation.
    ForeignKeyViolation(Box<Violation>),
    /// NOT NULL violation.
    NotNullViolation(Box<Violation>),
    /// CHECK violation.
    CheckViolation(Box<Violation>),
    /// Exclusion constraint violation (PostgreSQL).
    ExclusionViolation(Box<Violation>),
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
    /// A text value holds a character the database cannot read (PostgreSQL refuses a NUL in a
    /// text or JSON value; `SQLite` stores it, and refuses it in a `LIKE` pattern) and the statement names no column for it, such as a
    /// lookup. A write that names one is [`Error::UnstorableValue`].
    InvalidText {
        /// The database's own message (`invalid byte sequence for encoding "UTF8": 0x00`).
        message: String,
    },
    /// A value the database could not give back equal, refused before anything is stored: a
    /// decimal with more digits than SQLite keeps, a leap second on PostgreSQL, text with a NUL
    /// character on PostgreSQL, a JSON document that does not read back.
    UnstorableValue {
        /// The column the value was for; `None` when the statement does not tell.
        column: Option<String>,
        /// What is wrong with the value.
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
    /// A statement a protected session does not run
    /// ([`Db::pinned_protected`](crate::Db::pinned_protected)), and why.
    Refused(String),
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
        /// The server asked, as `host:port`.
        server: String,
    },
    /// The file of a SQLite database cannot be created, opened or written: its folder is not
    /// there or not writable, a file is in the way, or it is no database.
    DatabaseFile {
        /// The file the database URL names.
        path: String,
        /// What cannot be done, and what the operating system or SQLite said.
        message: String,
    },
    /// A new connection could not be opened (Rails `ConnectionNotEstablished`): the server is down,
    /// refuses the login, has no such database, and so on. Says which server and why.
    ConnectionNotEstablished(Box<ConnectFailure>),
    /// No connection became free in time (Rails `ConnectionTimeoutError`).
    PoolTimeout {
        /// The acquire timeout of the pool.
        timeout: std::time::Duration,
        /// How long the caller waited.
        waited: std::time::Duration,
        /// The pool that had none.
        pool: NamedPool,
    },
    /// Too many callers wait to hash or check a password already. Nothing was written; the same
    /// call can succeed a moment later. An HTTP server answers it with 503.
    PasswordQueueFull {
        /// How many may wait.
        waiting: usize,
    },
    /// `disconnect` or `clear_reloadable_connections` could not get every connection back in time (Rails
    /// `ExclusiveConnectionTimeoutError`).
    ExclusiveConnectionTimeout {
        /// The pool's checkout timeout.
        timeout: std::time::Duration,
        /// The pool that waited.
        pool: NamedPool,
    },
    /// The pool was closed.
    PoolClosed,
    /// A `load_async` query was started inside an executor scope that has ended
    /// ([`Db::with_executor`](crate::Db::with_executor)): Rails `FutureResult::Canceled`.
    AsyncCanceled,
    /// The server raised a warning and the policy is `Raise` (Rails `SQLWarning`).
    Warning(Box<Warning>),
    /// Bad URL, bad options, or misuse detected before a statement was sent.
    Configuration(String),
    /// A statement without `.on(..)` that had no database to run on, or that would have missed
    /// the open [`Db::begin`](crate::Db::begin) guard. Logged when it is dropped unseen.
    Scope(ScopeError),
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
    /// cache): the path and what the operating system said.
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
    /// A signed message did not verify (Rails `ActiveSupport::MessageVerifier::InvalidSignature`):
    /// `mismatched digest`, `mismatched purpose`, `expired` or `invalid message`.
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
    /// A `dependent = destroy_async` job ran while its owner still exists; it destroyed nothing (Rails
    /// `ActiveRecord::DestroyAssociationAsyncError`, "owner record not destroyed").
    OwnerNotDestroyed {
        /// The owner's model.
        model: &'static str,
    },
    /// No message catalog has this text (Rails `I18n::MissingTranslationData`).
    MissingTranslation {
        /// The key that was asked for.
        key: String,
    },
    /// A string attribute name no column, alias or attribute of the model answers to (Rails
    /// `ActiveModel::UnknownAttributeError`: "unknown attribute 'x' for Book.").
    UnknownAttribute {
        /// The model that was asked for the attribute.
        model: &'static str,
        /// The name that no column, alias or attribute answers to.
        name: String,
    },
    /// A write of a stored record would change a `#[column(readonly)]` column, which keeps the value
    /// the row was inserted with (Rails `ActiveRecord::ReadonlyAttributeError`).
    ReadonlyAttribute {
        /// The model the column belongs to.
        model: &'static str,
        /// The column.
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
        /// What would give it one (`drop_table is only reversible if given ..`), when
        /// something does.
        reason: Option<&'static str>,
    },
    /// Another process holds the migration lock.
    MigrationLocked,
    /// Rails `ConcurrentMigrationError`: the migration lock could not be released, another process
    /// took it.
    ConcurrentMigration,
    /// A destructive task against a database whose stored environment is protected
    /// (Rails `ProtectedEnvironmentError`).
    ProtectedEnvironment {
        /// The protected environment the database was last run in (`production`).
        environment: String,
    },
    /// A destructive task against a database last run in another environment than the
    /// current one (Rails `EnvironmentMismatchError`).
    EnvironmentMismatch {
        /// The environment the task is running in.
        current: String,
        /// The environment recorded in the database's `ar_internal_metadata`.
        stored: String,
    },
    /// The database has migrations but no stored environment
    /// (Rails `NoEnvironmentInSchemaError`).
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
    /// `InvalidMigrationTimestampError`). `limit` is that bound as a number.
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
        /// The name of each, in the same order.
        names: Vec<String>,
    },
    /// `SeaORM` migrated this database (Loco 1.x) and the ledger records none of the
    /// migrations it applied, so they would run again. Nothing was changed;
    /// [`Migrator::import`](crate::migrate::Migrator::import) records them.
    UnimportedMigrations {
        /// The table that records the migrations: `schema_migrations` unless it was named otherwise.
        ledger: String,
        /// How many migrations `seaql_migrations` lists.
        count: usize,
        /// Those the ledger does not record: all of them, or what 1.x applied after the import.
        missing: Vec<String>,
    },
    /// The database has tables but the ledger records no migration, so
    /// [`Migrator::prepare`](crate::migrate::Migrator::prepare) cannot tell what ran on it.
    /// Nothing was changed.
    UnrecordedDatabase {
        /// The table that records the migrations: `schema_migrations` unless it was named otherwise.
        ledger: String,
        /// The tables and views found.
        tables: Vec<String>,
    },
    /// `seaql_migrations` names migrations that are not in the code, so
    /// [`Migrator::import`](crate::migrate::Migrator::import) changed nothing.
    UnmatchedMigrations {
        /// The names, as `seaql_migrations` has them.
        names: Vec<String>,
    },
    /// PostgreSQL refused a prepared statement because a migration changed its table ("cached plan must not change
    /// result type"), inside a transaction, which cannot go on (Rails `PreparedStatementCacheExpired`). The statement
    /// is forgotten: run the transaction again. Outside a transaction the statement is prepared and sent again.
    PreparedStatementCacheExpired(DatabaseError),
    /// Any other database error.
    Database(DatabaseError),
}

/// The key a `find` looked for and found nothing under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyLookup {
    /// The key column; a composite key lists its columns, which Rails prints as an array.
    pub columns: Vec<&'static str>,
    /// The ids asked for, each as Rails' `inspect` writes it.
    pub ids: Vec<String>,
    /// How many rows the lookup found.
    pub found: usize,
    /// The ids that have no row, when the lookup says which (the ids given to an association, `set_ids`).
    pub missing: Vec<String>,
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
            Self::Database(e) | Self::PreparedStatementCacheExpired(e) => e.statement.as_deref(),
            _ => None,
        }
    }

    /// The values sent with the statement a database error came from (Rails `StatementInvalid#binds`); see
    /// [`DatabaseError::binds`].
    #[must_use]
    pub fn binds(&self) -> Option<&[crate::types::Value]> {
        match self {
            Self::Database(e) | Self::PreparedStatementCacheExpired(e) => e.binds(),
            _ => None,
        }
    }

    /// The pool the error came from (Rails `error.connection_pool`), comparable with
    /// [`Db::pool_id`](crate::Db::pool_id): the pool the statement ran on, for an error of the database, a
    /// constraint violation or a raised warning; the pool that gave no connection in time, for the two timeouts of a
    /// pool. `None` for any other error.
    #[must_use]
    pub fn connection_pool(&self) -> Option<u64> {
        match self {
            Self::Database(e) | Self::PreparedStatementCacheExpired(e) => e.connection_pool,
            Self::UniqueViolation(v)
            | Self::ForeignKeyViolation(v)
            | Self::NotNullViolation(v)
            | Self::CheckViolation(v)
            | Self::ExclusionViolation(v) => v.connection_pool,
            Self::PoolTimeout { pool, .. } | Self::ExclusiveConnectionTimeout { pool, .. } => {
                pool.0
            }
            Self::Warning(w) => w.connection_pool,
            _ => None,
        }
    }

    /// Record the pool the error came from, unless one is already named.
    #[must_use]
    pub fn in_pool(mut self, pool: u64) -> Self {
        let named = match &mut self {
            Self::Database(e) | Self::PreparedStatementCacheExpired(e) => &mut e.connection_pool,
            Self::UniqueViolation(v)
            | Self::ForeignKeyViolation(v)
            | Self::NotNullViolation(v)
            | Self::CheckViolation(v)
            | Self::ExclusionViolation(v) => &mut v.connection_pool,
            Self::PoolTimeout { pool, .. } | Self::ExclusiveConnectionTimeout { pool, .. } => {
                &mut pool.0
            }
            Self::Warning(w) => &mut w.connection_pool,
            _ => return self,
        };
        named.get_or_insert(pool);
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
                    missing: Vec::new(),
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

    /// Any other error as this one, for a callback that calls something fallible:
    /// `job.perform_later(..).await.map_err(Error::other)?`.
    ///
    /// An explicit conversion, not a `From` impl, as [`ValidationErrors::into_error`].
    #[must_use]
    pub fn other(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self::Other(std::sync::Arc::new(error))
    }

    /// The query that `sole` found more than one row for (Rails `SoleRecordExceeded#record`): count it, or
    /// read what it matched. It has the conditions, joins and order of the query, and not its
    /// `includes`. `None` for another error, another model, and a query with no model (raw SQL).
    ///
    #[cfg_attr(loco_orm_guide, doc = "```")]
    #[cfg_attr(not(loco_orm_guide), doc = "```ignore (needs the models of the guide)")]
    /// # use loco_orm::{guide::bookstore::*, prelude::*};
    /// # async fn run(db: &Db) -> Result<()> {
    /// let found = Customer::filter(Customer::last_name.eq("Lewis")).sole().on(db).await;
    /// if let Err(error) = &found
    ///     && let Some(twins) = error.relation::<Customer>()
    /// {
    ///     println!("{} customers have that name", twins.count().on(db).await?);
    /// }
    /// # Ok(()) }
    /// ```
    #[must_use]
    pub fn relation<M: crate::model::Model>(&self) -> Option<crate::Query<M>> {
        match self {
            Self::MultipleRows { query, .. } => query.of(),
            _ => None,
        }
    }

    /// The validation failures, when validation stopped the write.
    #[must_use]
    pub const fn validation(&self) -> Option<&ValidationErrors> {
        match self {
            Self::Validation(errors) => Some(errors),
            Self::HasOneNotSaved { errors, .. } => Some(errors),
            Self::StrictValidation { errors, .. } | Self::StrictCustom { errors, .. } => {
                Some(errors)
            }
            _ => None,
        }
    }

    /// True when sending the same work again can succeed.
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        if let Self::ConnectionNotEstablished(failure) = self {
            return failure.reason.is_transient();
        }
        matches!(
            self,
            Self::Deadlock
                | Self::SerializationFailure
                | Self::PreparedStatementCacheExpired(_)
                | Self::LockTimeout
                | Self::PoolTimeout { .. }
                | Self::PasswordQueueFull { .. }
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
            Self::NotFound { .. } | Self::NestedNotFound { .. } => "not_found",
            Self::MultipleRows { .. } => "multiple_rows",
            Self::Stale { .. } => "stale",
            Self::TableNotSpecified { .. } => "table_not_specified",
            Self::Aborted { .. }
            | Self::ReplaceNotSaved { .. }
            | Self::HasOneNotSaved { .. }
            | Self::OwnerNotSaved { .. }
            | Self::NotDestroyed { .. } => "aborted",
            Self::Validation(_) => "validation",
            Self::StrictValidation { .. } => "strict_validation",
            Self::StrictCustom { .. } => "strict_custom",
            Self::Other(_) => "other",
            Self::Decode { .. } => "decode",
            Self::UniqueViolation(_) => "unique_violation",
            Self::ForeignKeyViolation(_) => "foreign_key_violation",
            Self::NotNullViolation(_) => "not_null_violation",
            Self::CheckViolation(_) => "check_violation",
            Self::ExclusionViolation(_) => "exclusion_violation",
            Self::ValueOutOfRange { .. } => "value_out_of_range",
            Self::ValueTooLong { .. } => "value_too_long",
            Self::InvalidText { .. } => "invalid_text",
            Self::UnstorableValue { .. } => "unstorable_value",
            Self::Deadlock => "deadlock",
            Self::SerializationFailure => "serialization_failure",
            Self::LockTimeout => "lock_timeout",
            Self::StatementTimeout { .. } => "statement_timeout",
            Self::TransactionAborted => "transaction_aborted",
            Self::ReadOnly { .. } => "read_only",
            Self::Refused(_) => "refused",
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
            Self::DatabaseFile { .. } => "database_file",
            Self::ConnectionNotEstablished(_) => "connection_not_established",
            Self::PoolTimeout { .. } => "pool_timeout",
            Self::PasswordQueueFull { .. } => "password_queue_full",
            Self::ExclusiveConnectionTimeout { .. } => "exclusive_connection_timeout",
            Self::PoolClosed => "pool_closed",
            Self::AsyncCanceled => "async_canceled",
            Self::Warning(_) => "warning",
            Self::Configuration(_) | Self::Scope(_) | Self::ConnectionNotDefined { .. } => {
                "configuration"
            }
            Self::Io { .. } => "io",
            Self::UnfilteredWrite { .. } => "unfiltered_write",
            Self::TooManyRecords { .. } => "too_many_records",
            Self::UnknownPrimaryKey { .. } => "unknown_primary_key",
            Self::MissingTranslation { .. } => "missing_translation",
            Self::UnknownAttribute { .. } => "unknown_attribute",
            Self::ReadonlyAttribute { .. } => "readonly_attribute",
            Self::NoMethod { .. } => "no_method",
            Self::MultiparameterAssignment(_) => "multiparameter_assignment",
            Self::InvalidSignature(_) => "invalid_signature",
            Self::DeleteRestricted { .. } => "delete_restricted",
            Self::OwnerNotDestroyed { .. } => "owner_not_destroyed",
            Self::Unsupported { .. } => "unsupported",
            Self::Irreversible { .. } => "irreversible",
            // Rails raises `ConcurrentMigrationError` for a lock held elsewhere and for a lock that cannot be released.
            Self::MigrationLocked | Self::ConcurrentMigration => "migration_locked",
            Self::ProtectedEnvironment { .. } => "protected_environment",
            Self::EnvironmentMismatch { .. } => "environment_mismatch",
            Self::NoEnvironmentInSchema => "no_environment_in_schema",
            Self::MigrationDirty { .. } => "migration_dirty",
            Self::UnknownMigrationVersion { .. } => "unknown_migration_version",
            Self::InvalidMigrationTimestamp { .. } => "invalid_migration_timestamp",
            Self::PendingMigrations { .. } => "pending_migrations",
            Self::UnimportedMigrations { .. } => "unimported_migrations",
            Self::UnrecordedDatabase { .. } => "unrecorded_database",
            Self::UnmatchedMigrations { .. } => "unmatched_migrations",
            Self::PreparedStatementCacheExpired(_) => "prepared_statement_cache_expired",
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
                // The driver quotes the stored value it could not read.
                message: if hides_values_of(column) {
                    without_quoted(&message, |_| false)
                } else {
                    message
                },
                column: column.to_string(),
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
    #[allow(clippy::too_many_lines, reason = "one flat sequence of steps")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Warning(w) => write!(f, "[loco_orm::Warning] {w}"),
            Self::NotFound { model, lookup: None } => write!(f, "Couldn't find {model}"),
            // Rails' `RecordNotFound#message` of `find`.
            Self::NotFound { model, lookup: Some(lookup) } => {
                let KeyLookup { columns, ids, found, missing, conditions } = &**lookup;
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
                    many => {
                        write!(
                            f,
                            "Couldn't find all {} with '{column}': ({}){after} (found {found} results, but was looking for {}).",
                            pluralize(model),
                            many.join(", "),
                            many.len()
                        )?;
                        match missing.as_slice() {
                            [] => Ok(()),
                            [one] => write!(f, " Couldn't find {model} with {column} {one}."),
                            some => write!(
                                f,
                                " Couldn't find {} with {} {}.",
                                pluralize(model),
                                pluralize(&column),
                                some.join(", ")
                            ),
                        }
                    }
                }
            }
            Self::MultipleRows { model, .. } => write!(f, "Wanted only one {model}"),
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
                ..
            } => write!(f, "Failed to save the new associated {association}."),
            Self::HasOneNotSaved {
                association,
                existing: true,
                ..
            } => write!(
                f,
                "Failed to remove the existing associated {association}. The record failed to save after its foreign key was set to nil."
            ),
            Self::OwnerNotSaved { model, association } => write!(
                f,
                "You cannot call create unless the parent is saved ({model}#{association})"
            ),
            Self::NotDestroyed { model, key } => write!(f, "Failed to destroy {model} with {key}"),
            Self::Validation(errors) => {
                f.write_str("Validation failed: ")?;
                errors.write_full_messages(f)
            }
            Self::StrictValidation { message, .. } => f.write_str(message),
            Self::StrictCustom { error, .. } | Self::Other(error) => error.fmt(f),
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
            Self::ValueOutOfRange {
                column: Some(column),
                message,
            } => write!(f, "value out of range for `{column}`: {message}"),
            Self::ValueOutOfRange { message, .. } => write!(f, "value out of range: {message}"),
            Self::ValueTooLong {
                column: Some(column),
                message,
            } => write!(f, "value too long for `{column}`: {message}"),
            Self::ValueTooLong { message, .. } => write!(f, "value too long: {message}"),
            Self::InvalidText { message } => write!(f, "invalid text: {message}"),
            Self::UnstorableValue {
                column: Some(column),
                message,
            } => write!(f, "cannot store the value of `{column}`: {message}"),
            Self::UnstorableValue { message, .. } => write!(f, "cannot store a value: {message}"),
            Self::Deadlock => f.write_str("deadlock detected"),
            Self::SerializationFailure => f.write_str("serialization failure"),
            Self::LockTimeout => f.write_str("lock timeout"),
            Self::StatementTimeout {
                by: TimeoutSource::DatabaseLocked { waited },
            } => write!(
                f,
                "the database is locked: waited {:.3} seconds for another connection to finish its write",
                waited.as_secs_f64()
            ),
            Self::StatementTimeout { by } => write!(f, "statement timeout ({by:?})"),
            Self::TransactionAborted => f.write_str("transaction is aborted"),
            Self::ReadOnly { sql } if sql.is_empty() => f.write_str("connection is read-only"),
            Self::ReadOnly { sql } => write!(
                f,
                "Write query attempted while in readonly mode: {}",
                crate::driver::literals::loggable(sql, None)
            ),
            Self::Refused(reason) => write!(f, "refused: {reason}"),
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
            } => write!(
                f,
                "{} Load it with the records: add `.preload({model}::{association})` to the query.",
                strict_loading_message(model, association, target)
            ),
            Self::RolledBack => f.write_str("marked rollback-only: rolled back, not committed"),
            Self::ConnectionLost { phase } => write!(f, "connection lost ({phase:?})"),
            Self::ConnectionNotEstablished(failure) => write!(f, "{failure}"),
            Self::DatabaseFile { path, message } => write!(
                f,
                "cannot use the SQLite database `{path}`: {message}. Check the path in the database URL, and that this user may write to the file and to its folder"
            ),
            Self::NoDatabase { name, server } => write!(
                f,
                "Database not found: {name} at {server}. Available database configurations can be found in config/<env>.yaml.\n\nTo resolve this error:\n\n- Create the database by running:\n\n    cargo loco db create\n\n- Verify that the database URL in config/<env>.yaml names the right database.\n"
            ),
            Self::PoolTimeout {
                timeout, waited, ..
            } => write!(
                f,
                "could not obtain a connection from the pool within {:.3} seconds (waited {:.3} seconds); all pooled connections were in use",
                timeout.as_secs_f64(),
                waited.as_secs_f64()
            ),
            Self::PasswordQueueFull { waiting } => write!(
                f,
                "too many passwords are waiting to be hashed (at most {waiting} may wait); try again in a moment"
            ),
            Self::ExclusiveConnectionTimeout { timeout, .. } => write!(
                f,
                "could not obtain ownership of all database connections in {} seconds",
                timeout.as_secs_f64()
            ),
            Self::PoolClosed => f.write_str("the pool is closed"),
            Self::AsyncCanceled => f.write_str("the asynchronous query was canceled"),
            Self::Configuration(message) => write!(f, "configuration: {message}"),
            Self::Scope(error) => write!(f, "configuration: {error}"),
            Self::ConnectionNotDefined {
                connection_name,
                shard,
                role,
            } => f.write_str(&Self::connection_not_defined_text(connection_name, shard, role)),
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
            Self::OwnerNotDestroyed { model } => write!(f, "owner record not destroyed: {model}"),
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
            Self::MissingTranslation { key } => write!(f, "Translation missing: {key}"),
            Self::UnknownAttribute { model, name } => {
                write!(f, "unknown attribute '{name}' for {model}.")
            }
            Self::ReadonlyAttribute { name, .. } => write!(f, "{name} is marked as readonly"),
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
            Self::Irreversible {
                version,
                operation,
                reason,
            } => {
                write!(f, "migration {version} cannot be reversed: {operation}")?;
                reason.map_or(Ok(()), |reason| write!(f, " ({reason})"))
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
                "You are attempting to modify a database that was last run in `{stored}` environment. \
                 You are running in `{current}` environment. If this is the right database, run the \
                 migrations in `{current}` first (`cargo loco db migrate`)"
            ),
            Self::NoEnvironmentInSchema => f.write_str(
                "Environment data not found in the schema. To store it, run the migrations again \
                 (`cargo loco db migrate`), with `Migrator::environment` or \
                 `ConnectOptions::environment` outside a Loco app",
            ),
            Self::MigrationDirty {
                version,
                completed_operations,
            } => write!(
                f,
                "migration {version} stopped half way, after {completed_operations} of its \
                 operations, and no migration runs until that is settled. Run `cargo loco db \
                 migrations repair`"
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
            Self::PendingMigrations { versions, names } => {
                f.write_str("migrations are pending; run them before continuing:")?;
                for (version, name) in versions.iter().zip(names) {
                    write!(f, " {version}_{name}")?;
                }
                Ok(())
            }
            Self::UnimportedMigrations {
                ledger,
                count,
                missing,
            } if missing.len() < *count => write!(
                f,
                "Loco 1.x migrated this database again after its records were carried over: \
                 `{ledger}` does not record {}. Nothing was changed. \
                 Run `cargo loco db migrations import` again to carry the rest over",
                missing.join(", ")
            ),
            Self::UnimportedMigrations { ledger, count, .. } => write!(
                f,
                "this database was migrated by Loco 1.x: `seaql_migrations` lists {count} applied \
                 migration{} and `{ledger}` records none of them. Nothing was changed. \
                 Run `cargo loco db migrations import` to carry the records over",
                if *count == 1 { "" } else { "s" }
            ),
            Self::UnrecordedDatabase { ledger, tables } => {
                let shown = tables.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
                let more = match tables.len().saturating_sub(5) {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                write!(
                    f,
                    "the database has tables ({shown}{more}) but `{ledger}` records no \
                     migration, so there is no telling which ones ran on it. Nothing was changed. \
                     If this is the wrong database, correct the connection URL. If migrations \
                     built these tables, restore the rows of `{ledger}` (one per \
                     migration that ran). If they did not, run `cargo loco db migrate` to apply \
                     every migration beside them, or `cargo loco db reset` to drop everything \
                     and start again"
                )
            }
            Self::UnmatchedMigrations { names } => write!(
                f,
                "`seaql_migrations` lists migrations that are not in the app: {}. Nothing was \
                 changed. Give each one a module of the same name in `src/migrations/`",
                names.join(", ")
            ),
            Self::Database(e) | Self::PreparedStatementCacheExpired(e) => {
                write!(f, "database error: {}", e.message)?;
                e.advice().map_or(Ok(()), |advice| write!(f, ". {advice}"))
            }
        }
    }
}

impl std::error::Error for Error {}

// The message text helpers live in `text`.
mod text;
pub(crate) use text::{fx, pluralize};
pub use text::{humanize, interpolate};

/// One warning a statement raised.
#[derive(Clone, PartialEq, Eq)]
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
    /// The pool the statement ran on; see [`Error::connection_pool`].
    pub connection_pool: Option<u64>,
}

/// Without the pool, whose number is an address and means nothing in a log.
impl fmt::Debug for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Warning")
            .field("level", &self.level)
            .field("message", &self.message)
            .field("sqlstate", &self.sqlstate)
            .field("sql", &self.sql)
            .finish_non_exhaustive()
    }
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

/// The text of Rails' `StrictLoadingViolationError`, for the error and for the log a `:log` action writes.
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
