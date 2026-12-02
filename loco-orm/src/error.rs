//! The one error type (SPEC §8).

use std::fmt;

use crate::exec::Dialect;

/// Result alias used across the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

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
}

/// Validation failures, one entry per field.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ValidationErrors {
    errors: Vec<(String, String)>,
}

impl ValidationErrors {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// A set with one entry.
    pub fn single(field: impl Into<String>, message: impl Into<String>) -> Self {
        let mut errors = Self::default();
        errors.add(field, message);
        errors
    }

    /// Record a failure for a field.
    pub fn add(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.errors.push((field.into(), message.into()));
    }

    /// True when nothing failed.
    pub fn is_empty(&self) -> bool {
        self.errors.is_empty()
    }

    /// `(field, message)` pairs in the order they were recorded.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.errors.iter().map(|(f, m)| (f.as_str(), m.as_str()))
    }
}

impl fmt::Display for ValidationErrors {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for (field, message) in &self.errors {
            if !first {
                f.write_str("; ")?;
            }
            first = false;
            write!(f, "{field} {message}")?;
        }
        Ok(())
    }
}

/// Every failure loco-orm reports.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// A row that had to exist does not.
    NotFound { model: &'static str },
    /// `one()` matched more than one row.
    MultipleRows { model: &'static str },
    /// Optimistic lock failure.
    Stale { model: &'static str, key: String },
    /// Validation failed before any statement was sent.
    Validation(ValidationErrors),
    /// A stored value could not be decoded into the declared Rust type.
    Decode { model: &'static str, column: String, message: String },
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
    ValueOutOfRange { column: Option<String>, message: String },
    /// A string is longer than the column allows.
    ValueTooLong { column: Option<String>, message: String },
    /// The database chose this statement as a deadlock victim.
    Deadlock,
    /// Serializable or repeatable-read conflict.
    SerializationFailure,
    /// A lock could not be taken in time.
    LockTimeout,
    /// The statement ran past its deadline.
    StatementTimeout { by: TimeoutSource },
    /// The PostgreSQL transaction is aborted; only rollback is accepted.
    TransactionAborted,
    /// A write reached a read-only connection.
    ReadOnly,
    /// The connection was lost.
    ConnectionLost { phase: Phase },
    /// No connection became free in time.
    PoolTimeout,
    /// The pool was closed.
    PoolClosed,
    /// Bad URL, bad options, or misuse detected before a statement was sent.
    Configuration(String),
    /// The dialect cannot do this.
    Unsupported { feature: &'static str, dialect: Dialect },
    /// A migration cannot be reversed.
    Irreversible { version: String, operation: String },
    /// Another process holds the migration lock.
    MigrationLocked,
    /// A migration stopped half way.
    MigrationDirty { version: String, completed_operations: usize },
    /// Any other database error.
    Database(DatabaseError),
}

impl Error {
    /// True when sending the same work again can succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Error::Deadlock
                | Error::SerializationFailure
                | Error::LockTimeout
                | Error::PoolTimeout
                | Error::ConnectionLost { phase: Phase::BeforeSend }
                | Error::ConnectionLost { phase: Phase::InTransaction }
        )
    }

    /// True when the work may or may not have been applied.
    pub fn outcome_unknown(&self) -> bool {
        matches!(
            self,
            Error::ConnectionLost { phase: Phase::Commit }
                | Error::ConnectionLost { phase: Phase::AutocommitWrite }
        )
    }

    /// The violated constraint's name, when the database reported one.
    pub fn constraint(&self) -> Option<&str> {
        match self {
            Error::UniqueViolation(v)
            | Error::ForeignKeyViolation(v)
            | Error::NotNullViolation(v)
            | Error::CheckViolation(v)
            | Error::ExclusionViolation(v) => v.constraint.as_deref(),
            _ => None,
        }
    }

    /// A short, stable label for metrics and logs.
    pub fn label(&self) -> &'static str {
        match self {
            Error::NotFound { .. } => "not_found",
            Error::MultipleRows { .. } => "multiple_rows",
            Error::Stale { .. } => "stale",
            Error::Validation(_) => "validation",
            Error::Decode { .. } => "decode",
            Error::UniqueViolation(_) => "unique_violation",
            Error::ForeignKeyViolation(_) => "foreign_key_violation",
            Error::NotNullViolation(_) => "not_null_violation",
            Error::CheckViolation(_) => "check_violation",
            Error::ExclusionViolation(_) => "exclusion_violation",
            Error::ValueOutOfRange { .. } => "value_out_of_range",
            Error::ValueTooLong { .. } => "value_too_long",
            Error::Deadlock => "deadlock",
            Error::SerializationFailure => "serialization_failure",
            Error::LockTimeout => "lock_timeout",
            Error::StatementTimeout { .. } => "statement_timeout",
            Error::TransactionAborted => "transaction_aborted",
            Error::ReadOnly => "read_only",
            Error::ConnectionLost { .. } => "connection_lost",
            Error::PoolTimeout => "pool_timeout",
            Error::PoolClosed => "pool_closed",
            Error::Configuration(_) => "configuration",
            Error::Unsupported { .. } => "unsupported",
            Error::Irreversible { .. } => "irreversible",
            Error::MigrationLocked => "migration_locked",
            Error::MigrationDirty { .. } => "migration_dirty",
            Error::Database(_) => "database",
        }
    }

    /// Attach the model and column to a decode error raised by the driver.
    #[doc(hidden)]
    pub fn in_column(self, model: &'static str, column: &str) -> Self {
        match self {
            Error::Decode { message, .. } => {
                Error::Decode { model, column: column.to_string(), message }
            }
            other => other,
        }
    }

    pub(crate) fn decode(index: usize, message: impl Into<String>) -> Self {
        Error::Decode { model: "", column: format!("#{index}"), message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NotFound { model } => write!(f, "{model}: record not found"),
            Error::MultipleRows { model } => write!(f, "{model}: more than one row matched"),
            Error::Stale { model, key } => write!(f, "{model} {key}: stale record"),
            Error::Validation(errors) => write!(f, "validation failed: {errors}"),
            Error::Decode { model, column, message } => {
                write!(f, "cannot decode {model}.{column}: {message}")
            }
            Error::UniqueViolation(v) => write!(f, "unique violation: {}", v.message),
            Error::ForeignKeyViolation(v) => write!(f, "foreign key violation: {}", v.message),
            Error::NotNullViolation(v) => write!(f, "not-null violation: {}", v.message),
            Error::CheckViolation(v) => write!(f, "check violation: {}", v.message),
            Error::ExclusionViolation(v) => write!(f, "exclusion violation: {}", v.message),
            Error::ValueOutOfRange { message, .. } => write!(f, "value out of range: {message}"),
            Error::ValueTooLong { message, .. } => write!(f, "value too long: {message}"),
            Error::Deadlock => f.write_str("deadlock detected"),
            Error::SerializationFailure => f.write_str("serialization failure"),
            Error::LockTimeout => f.write_str("lock timeout"),
            Error::StatementTimeout { by } => write!(f, "statement timeout ({by:?})"),
            Error::TransactionAborted => f.write_str("transaction is aborted"),
            Error::ReadOnly => f.write_str("connection is read-only"),
            Error::ConnectionLost { phase } => write!(f, "connection lost ({phase:?})"),
            Error::PoolTimeout => f.write_str("timed out waiting for a connection"),
            Error::PoolClosed => f.write_str("the pool is closed"),
            Error::Configuration(message) => write!(f, "configuration: {message}"),
            Error::Unsupported { feature, dialect } => {
                write!(f, "{feature} is not supported on {dialect:?}")
            }
            Error::Irreversible { version, operation } => {
                write!(f, "migration {version} cannot be reversed: {operation}")
            }
            Error::MigrationLocked => f.write_str("another process holds the migration lock"),
            Error::MigrationDirty { version, completed_operations } => write!(
                f,
                "migration {version} stopped after {completed_operations} operations"
            ),
            Error::Database(e) => write!(f, "database error: {}", e.message),
        }
    }
}

impl std::error::Error for Error {}
