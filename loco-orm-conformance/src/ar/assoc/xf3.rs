//! Unit XF: autosave over a `has_one :through` (`autosave_association_test.rb`
//! `TestAutosaveAssociationOnAHasOneThroughAssociation`).
#![allow(missing_docs)]
use loco_orm::prelude::*;

pub const OH_NOES: &str = "Oh noes!";

/// `Organization` whose `save` raises after `super`: any write of the stored row fails.
#[model(table = "organizations", callbacks)]
pub struct Xf3Organization {
    pub id: Id<Xf3Organization>,
    pub name: Option<String>,
}

impl Callbacks for Xf3Organization {
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        if op == Op::Update {
            return Err(Error::Configuration(OH_NOES.to_owned()));
        }
        Ok(())
    }
}

/// `Member`: `has_one :member_detail`, `has_one :organization, through: :member_detail`.
#[model(table = "members")]
#[has_one(member_detail: Xf3MemberDetail, foreign_key = member_id)]
#[has_one(organization: Xf3Organization, through = member_detail, source = organization)]
pub struct Xf3Member {
    pub id: Id<Xf3Member>,
    pub name: Option<String>,
}

#[model(table = "member_details")]
#[belongs_to(member: Xf3Member, foreign_key = member_id)]
#[belongs_to(organization: Xf3Organization, foreign_key = organization_id)]
pub struct Xf3MemberDetail {
    pub id: Id<Xf3MemberDetail>,
    pub member_id: Option<Id<Xf3Member>>,
    pub organization_id: Option<Id<Xf3Organization>>,
}
