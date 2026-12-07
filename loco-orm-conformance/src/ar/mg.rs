//! Unit MG (D229): models of the migration DDL remainders, over tables the tests create
//! themselves (`sections` of `unique_constraint_test.rb`, `invoices` of
//! `exclusion_constraint_test.rb`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `class Section < ActiveRecord::Base`: `sections (position integer NOT NULL)`.
#[model(table = "sections")]
pub struct Section {
    pub id: Id<Section>,
    pub position: i32,
}

/// `class Invoice < ActiveRecord::Base`: `invoices (start_date date, end_date date)`.
#[model(table = "invoices")]
pub struct Invoice {
    pub id: Id<Invoice>,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
}

/// `class Thing < ActiveRecord::Base` under `table_name_prefix = "p_"` and
/// `table_name_suffix = "_s"` (`migration_test.rb`'s `WeNeedThings`): the table is named in full.
#[model(table = "p_things_s")]
pub struct Thing {
    pub id: Id<Thing>,
    pub content: Option<String>,
}
crate::ser_model!(Thing);

/// `Thing` after `RenameThings`: `p_awesome_things_s`.
#[model(table = "p_awesome_things_s")]
pub struct AwesomeThing {
    pub id: Id<AwesomeThing>,
    pub content: Option<String>,
}

/// `class Reminder < ActiveRecord::Base` under `prefix_` / `_suffix` (`WeNeedReminders`).
#[model(table = "prefix_reminders_suffix")]
pub struct Reminder {
    pub id: Id<Reminder>,
    pub content: Option<String>,
    pub remind_at: Option<NaiveDateTime>,
}
crate::ser_model!(Reminder);
