//! Unit AH (D393): models of the polymorphic-reference rows that name their own columns.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Member` (`members`).
#[model(table = "members")]
pub struct AhMember {
    pub id: Id<AhMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(AhMember);

/// `Sponsor` (`sponsors`): `belongs_to :thing, polymorphic: true, foreign_type: :sponsorable_type,
/// foreign_key: :sponsorable_id`, closed over `Member`.
#[model(table = "sponsors")]
pub struct AhSponsor {
    pub id: Id<AhSponsor>,
    pub club_id: Option<i32>,
    #[morph_to(AhMember = "Member", foreign_type = sponsorable_type, foreign_key = sponsorable_id)]
    pub thing: Option<AhThing>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(AhSponsor);
