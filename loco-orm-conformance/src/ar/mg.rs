//! Unit MG (D229): models of the migration DDL remainders, over tables the tests create
//! themselves (`sections` of `unique_constraint_test.rb`, `invoices` of
//! `exclusion_constraint_test.rb`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `class Section < ActiveRecord::Base`: `sections (position integer NOT NULL)`.
#[model(table_name = "sections")]
pub struct Section {
    pub id: Id<Section>,
    pub position: i32,
}

/// `class Invoice < ActiveRecord::Base`: `invoices (start_date date, end_date date)`.
#[model(table_name = "invoices")]
pub struct Invoice {
    pub id: Id<Invoice>,
    pub start_date: Option<Date>,
    pub end_date: Option<Date>,
}

/// `class Thing < ActiveRecord::Base` under `table_name_prefix = "p_"` and
/// `table_name_suffix = "_s"` (`migration_test.rb`'s `WeNeedThings`): the table is named in full.
#[model(table_name = "p_things_s")]
pub struct Thing {
    pub id: Id<Thing>,
    pub content: Option<String>,
}
crate::ser_model!(Thing);

/// `Thing` after `RenameThings`: `p_awesome_things_s`.
#[model(table_name = "p_awesome_things_s")]
pub struct AwesomeThing {
    pub id: Id<AwesomeThing>,
    pub content: Option<String>,
}

/// `class Reminder < ActiveRecord::Base` under `prefix_` / `_suffix` (`WeNeedReminders`).
#[model(table_name = "prefix_reminders_suffix")]
pub struct Reminder {
    pub id: Id<Reminder>,
    pub content: Option<String>,
    pub remind_at: Option<NaiveDateTime>,
}
crate::ser_model!(Reminder);

/// `new_isolated_reminder_class` with no prefix or suffix: the model names `reminders`
/// (`proper_table_name(reminder_class)`, `migration_test` L848 and L850).
pub mod pm_reminder_plain {
    use loco_orm::prelude::*;

    #[model]
    pub struct Reminder {
        pub id: Id<Reminder>,
    }
}

/// The same class with its own `table_name_prefix = "prefix_"` and `table_name_suffix = "_suffix"`
/// (L858): the model's affixes, not `ActiveRecord::Base`'s, name its table.
pub mod pm_reminder_affixed {
    use loco_orm::prelude::*;

    #[model(table_prefix = "prefix_", table_suffix = "_suffix")]
    pub struct Reminder {
        pub id: Id<Reminder>,
    }
}
