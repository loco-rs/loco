//! Unit W2: the singular association-writer fixture models (D122). Each struct is its own
//! model over a fixture table with the relations a port writes through.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Account` for `belongs_to :firm` (`account.rb`), the key typed as the firm's.
#[model(table = "accounts")]
#[belongs_to(firm: crate::ar::assoc::w1::WFirm)]
pub struct BAccount {
    pub id: Id<BAccount>,
    pub firm_id: Option<Id<crate::ar::assoc::w1::WFirm>>,
    pub credit_limit: Option<i32>,
}
crate::ser_model!(BAccount);

/// `Member` (`member.rb`): `has_one :member_detail`, `has_one :organization, through:
/// :member_detail`.
#[model(table = "members")]
#[has_one(member_detail: DetailRow, foreign_key = member_id)]
#[has_one(organization: OrgRow, through = member_detail)]
pub struct MemberRow {
    pub id: Id<MemberRow>,
    pub name: Option<String>,
}
crate::ser_model!(MemberRow);

/// `MemberDetail`: `belongs_to :member`, `belongs_to :organization`.
#[model(table = "member_details")]
#[belongs_to(member: MemberRow)]
#[belongs_to(organization: OrgRow)]
pub struct DetailRow {
    pub id: Id<DetailRow>,
    pub member_id: Option<Id<MemberRow>>,
    pub organization_id: Option<Id<OrgRow>>,
    pub extra_data: Option<String>,
}
crate::ser_model!(DetailRow);

/// `Organization`: `has_many :member_details`, `has_many :members, through: :member_details`.
#[model(table = "organizations")]
#[has_many(member_details: DetailRow, foreign_key = organization_id)]
#[has_many(members: MemberRow, through = member_details, source = member)]
pub struct OrgRow {
    pub id: Id<OrgRow>,
    pub name: Option<String>,
}
crate::ser_model!(OrgRow);
