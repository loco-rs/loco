//! Rails' integer-backed `enum :col, { name: n }` declarations (`#[db_enum(int)]`, D191) of the
//! test schema. `tools/gen_schema.py` (`INT_ENUMS`) points the generated skeletons here.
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
    pub fn name(self) -> &'static str {
        match self {
            LastRead::Unread => "unread",
            LastRead::Reading => "reading",
            LastRead::Read => "read",
        }
    }
}

impl Ser for LastRead {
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
    pub fn name(self) -> &'static str {
        match self {
            CompanyStatus::Active => "active",
            CompanyStatus::Suspended => "suspended",
        }
    }
}

impl Ser for CompanyStatus {
    fn ser(&self) -> Value {
        json!(self.name())
    }
}
