//! Unit MI / D262: models for rows that need a declaration no shared model has.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `UniqueReply`: `validates_uniqueness_of :content, scope: "parent_id"` over the topics table. The
/// scope is mirrored; Rails' `type IN (..)` filter on the rule's own query is not (a rule here reads
/// every row of its declaring model's table, so the filter would match nothing extra in these ports).
/// A rule reads the rows of its declaring model's table, so a `SillyUniqueReply` (same table, same rule) collides
/// with it, and a reply without the rule does not (`sti-unique-defining-class`).
#[model(table = "topics")]
pub struct MiUniqueReply {
    pub id: Id<MiUniqueReply>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[validate(unique(scope = parent_id))]
    pub content: Option<String>,
    pub parent_id: Option<i64>,
}
crate::ser_model!(MiUniqueReply);

/// `Reply`: no rule.
#[model(table = "topics")]
pub struct MiPlainReply {
    pub id: Id<MiPlainReply>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<i64>,
}
crate::ser_model!(MiPlainReply);

/// `Wizard` (`validates_uniqueness_of :name`) and `IneptWizard` (`validates_uniqueness_of :city`)
/// with their subclasses `Conjurer` and `Thaumaturgist`: one table, one set of rules.
#[model(table = "inept_wizards")]
pub struct MiWizard {
    pub id: Id<MiWizard>,
    #[validate(unique)]
    pub name: String,
    #[validate(unique)]
    pub city: String,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(MiWizard);
