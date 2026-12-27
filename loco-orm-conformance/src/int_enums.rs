//! Rails' integer-backed `enum :col, { name: n }` declarations (`#[db_enum(int)]`, D191) of the
//! test schema. `tools/gen_schema.py` (`INT_ENUMS`) points the generated skeletons here.
//!
//! Each enum serialises as Rails does in the oracle: by name.

use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

/// `Book.last_read` (`book.rb`: `enum :last_read, { unread: 0, reading: 2, read: 3, forgotten: nil }`;
/// `forgotten` is NULL, so the column is an `Option`).
#[db_enum(int)]
pub enum LastRead {
    Unread = 0,
    Reading = 2,
    Read = 3,
}

impl LastRead {
    /// The Rails name of the value.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Reading => "reading",
            Self::Read => "read",
        }
    }
}

impl Ser for LastRead {
    fn ser(&self) -> Value {
        json!(self.name())
    }
}

/// `Book.status` (`book.rb`: `enum :status, [:proposed, :written, :published]`).
#[db_enum(int)]
pub enum BookStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

impl BookStatus {
    /// The Rails name of the value.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Written => "written",
            Self::Published => "published",
        }
    }
}

impl Ser for BookStatus {
    fn ser(&self) -> Value {
        json!(self.name())
    }
}

/// `Company.status` (`company.rb`: `enum :status, [:active, :suspended]`).
#[db_enum(int)]
pub enum CompanyStatus {
    Active = 0,
    Suspended = 1,
}

impl CompanyStatus {
    /// The Rails name of the value.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Suspended => "suspended",
        }
    }
}

impl Ser for CompanyStatus {
    fn ser(&self) -> Value {
        json!(self.name())
    }
}

/// Every integer-backed `enum :col, ..` of the Rails test models by `(table, column)`, with the
/// name each stored integer has (`book.rb`, `comment.rb`, `company.rb`). Rails prints an enum
/// attribute by name, so a record's attributes are serialised through this table
/// (`ser::record`); only the columns the typed models read as `#[db_enum(int)]` also have an
/// enum above.
/// A table, a column, and the names of its integer values.
type Names = (&'static str, &'static str, &'static [(i64, &'static str)]);

const NAMES: &[Names] = &[
    (
        "books",
        "status",
        &[(0, "proposed"), (1, "written"), (2, "published")],
    ),
    (
        "books",
        "last_read",
        &[(0, "unread"), (2, "reading"), (3, "read")],
    ),
    ("books", "nullable_status", &[(0, "single"), (1, "married")]),
    (
        "books",
        "language",
        &[(0, "english"), (1, "spanish"), (2, "french")],
    ),
    (
        "books",
        "author_visibility",
        &[(0, "visible"), (1, "invisible")],
    ),
    (
        "books",
        "illustrator_visibility",
        &[(0, "visible"), (1, "invisible")],
    ),
    (
        "books",
        "font_size",
        &[(0, "small"), (1, "medium"), (2, "large")],
    ),
    (
        "books",
        "difficulty",
        &[(0, "easy"), (1, "medium"), (2, "hard")],
    ),
    (
        "books",
        "boolean_status",
        &[(1, "enabled"), (0, "disabled")],
    ),
    ("comments", "label", &[(0, "default"), (1, "child")]),
    ("companies", "status", &[(0, "active"), (1, "suspended")]),
    ("parrots", "breed", &[(0, "african"), (1, "australian")]),
];

/// `enum :col, { label: nil }`: the label Rails prints for a NULL column (`book.rb`:
/// `last_read` has `forgotten: nil`).
const NULL_LABELS: &[(&str, &str, &str)] = &[("books", "last_read", "forgotten")];

/// The label Rails prints for a NULL in `table.column`, when that enum has a label for NULL.
#[must_use]
pub fn null_label(table: &str, column: &str) -> Option<&'static str> {
    NULL_LABELS
        .iter()
        .find(|(t, c, _)| *t == table && *c == column)
        .map(|(_, _, label)| *label)
}

/// The Rails name of the integer stored in `table.column`, when that column is an enum.
#[must_use]
pub fn enum_name(table: &str, column: &str, stored: i64) -> Option<&'static str> {
    NAMES
        .iter()
        .find(|(t, c, _)| *t == table && *c == column)
        .and_then(|(_, _, names)| {
            names
                .iter()
                .find(|(n, _)| *n == stored)
                .map(|(_, name)| *name)
        })
}
