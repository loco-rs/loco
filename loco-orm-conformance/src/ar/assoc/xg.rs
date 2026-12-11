//! Unit XG: the virtual attributes of `dirty_test.rb` (`attribute :non_persisted_attribute, :string` on
//! `people`, `attribute :field, :string` on `pirates`): a `#[transient]` field is such an attribute, listed by
//! `attribute_names()` and stored nowhere.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Class.new(ActiveRecord::Base) { self.table_name = "people"; attribute :non_persisted_attribute, :string }`.
#[model(table = "people")]
pub struct VirtualPerson {
    pub id: Id<VirtualPerson>,
    pub first_name: String,
    #[column(max_len = 1)]
    pub gender: Option<String>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
    #[transient]
    pub non_persisted_attribute: Option<String>,
}

/// `Class.new(ActiveRecord::Base) { self.table_name = "pirates"; attribute :field, :string }`.
#[model(table = "pirates")]
pub struct FieldPirate {
    pub id: Id<FieldPirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
    pub non_validated_parrot_id: Option<i32>,
    pub created_on: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
    #[transient]
    pub field: Option<String>,
}
