// has_one_through_associations_test.rb:371 `members(:groucho).club_through_many` raises `HasOneThroughCantAssociateThroughCollection`. A `has_one` through a
// `has_many` is rejected when the model compiles.

use loco_orm::prelude::*;

#[model(table_name = "clubs")]
pub struct Club {
    pub id: Id<Club>,
}

#[model(table_name = "memberships")]
#[belongs_to(member: Member)]
#[belongs_to(club: Club)]
pub struct Membership {
    pub id: Id<Membership>,
    pub member_id: Id<Member>,
    pub club_id: Id<Club>,
}

#[model(table_name = "members")]
#[has_many(memberships: Membership)]
#[has_one(club_through_many: Club, through = memberships, source = club)]
pub struct Member {
    pub id: Id<Member>,
}

fn main() {}
