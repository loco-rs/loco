// has_one_through_associations_test.rb:377 `@member.premium_club` (a has_one through a polymorphic source) raises `HasOneAssociationPolymorphicThroughError`. A `through` relation whose source is a
// `morph_to` is rejected when the model compiles.

use loco_orm::prelude::*;

#[model(table_name = "clubs")]
pub struct Club {
    pub id: Id<Club>,
}

#[model(table_name = "memberships")]
#[belongs_to(member: Member)]
pub struct Membership {
    pub id: Id<Membership>,
    pub member_id: Id<Member>,
    #[polymorphic(Club)]
    pub club: Joined,
}

#[model(table_name = "members")]
#[has_one(membership: Membership)]
#[has_one(premium_club: Club, through = membership, source = club)]
pub struct Member {
    pub id: Id<Member>,
}

fn main() {}
