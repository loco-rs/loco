//! Hand-written models for Active Record fixture ports.
//!
//! Used where the generated skeleton in [`crate::models`] cannot be used as it is.
//!
//! A skeleton is one `#[model]` per table with every `created_at`/`updated_at`
//! unmanaged and no `#[lock_version]`. A port that needs managed timestamps, or
//! a table the skeleton gets wrong, declares its own model here, over the same
//! table. The generated one stays the answer for everything else.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `accounts`, without the 63-character `aaaa…` column.
///
/// The SQLite schema spells it with 64, so the skeleton's `SELECT` fails there. Rails' `Account` has no
/// `updated_at` writes in the ports that use it, so it stays unmanaged.
#[model(table = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Account);

/// `minivans`, keyed on `minivan_id`.
///
/// Rails declares `self.primary_key = "minivan_id"` on a table that has no key
/// constraint, so the skeleton generator left it out.
#[model(table = "minivans")]
pub struct Minivan {
    #[key]
    pub minivan_id: String,
    pub name: Option<String>,
    pub speedometer_id: Option<String>,
    pub color: Option<String>,
}
crate::ser_model!(Minivan);
