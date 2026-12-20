//! Unit XF: autosave over a `has_one :through` (`autosave_association_test.rb`
//! `TestAutosaveAssociationOnAHasOneThroughAssociation`).
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]
use loco_orm::prelude::*;

pub const OH_NOES: &str = "Oh noes!";

/// `Organization` whose `save` raises after `super`: any write of the stored row fails.
#[model(table_name = "organizations", callbacks)]
pub struct Xf3Organization {
    pub id: Id<Xf3Organization>,
    pub name: Option<String>,
}

impl Callbacks for Xf3Organization {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        if op == Op::Update {
            return Err(Error::Configuration(OH_NOES.to_owned()));
        }
        Ok(())
    }
}

/// `Member`: `has_one :member_detail`, `has_one :organization, through: :member_detail`.
#[model(table_name = "members")]
#[has_one(member_detail: Xf3MemberDetail, foreign_key = member_id)]
#[has_one(organization: Xf3Organization, through = member_detail, source = organization)]
pub struct Xf3Member {
    pub id: Id<Xf3Member>,
    pub name: Option<String>,
}

#[model(table_name = "member_details")]
#[belongs_to(member: Xf3Member, foreign_key = member_id)]
#[belongs_to(organization: Xf3Organization, foreign_key = organization_id)]
pub struct Xf3MemberDetail {
    pub id: Id<Xf3MemberDetail>,
    pub member_id: Option<Id<Xf3Member>>,
    pub organization_id: Option<Id<Xf3Organization>>,
}

/// `Entry`: `delegated_type :entryable`, `accepts_nested_attributes_for :entryable`.
#[model(table_name = "entries")]
pub struct Xf3Entry {
    pub id: Id<Xf3Entry>,
    #[polymorphic(Xf3Message = "Message")]
    pub entryable: Xf3EntryEntryable,
    pub account_id: i64,
}

#[model(table_name = "messages", params)]
pub struct Xf3Message {
    pub id: Id<Xf3Message>,
    pub subject: Option<String>,
}

/// `Author` (`authors`), for the reversed `has_one` through row.
#[model(table_name = "authors")]
pub struct Xf3Author {
    pub id: Id<Xf3Author>,
    pub name: String,
}
