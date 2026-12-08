//! Unit MI / D262: models for rows that need a declaration no shared model has.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `UniqueReply`: `validates_uniqueness_of :content, scope: "parent_id"` over the topics table.
///
/// The scope is mirrored. Rails' `type IN (..)` filter on the rule's own query is not: a rule
/// here reads every row of its declaring model's table, so the filter would match nothing extra
/// in these ports. A `SillyUniqueReply` (same table, same rule) therefore collides with it, and
/// a reply without the rule does not (`sti-unique-defining-class`).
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

/// `Company` with `type` as plain text (`inheritance_test.rb:46`): the stored discriminator is read
/// back as written, including a blank one that Rails' `Company` reads as the base class.
#[model(table = "companies")]
pub struct MiBlankCompany {
    pub id: Id<MiBlankCompany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
}
crate::ser_model!(MiBlankCompany);

/// The class names `SillyReply` stores in `topics.type`.
#[db_enum]
pub enum MiTopicKind {
    #[stored("SillyReply")]
    SillyReply,
}

/// `SillyReply < Topic` (`reply.rb`): a single-table subclass, so every read adds
/// `"topics"."type" = 'SillyReply'` (`bind_parameter_test.rb`'s statement-cache rows).
#[model(table = "topics", sti(column = type_, kinds = [MiTopicKind::SillyReply]))]
pub struct MiSillyReply {
    pub id: Id<MiSillyReply>,
    #[column(name = "type")]
    pub type_: MiTopicKind,
}
crate::ser_model!(MiSillyReply);
