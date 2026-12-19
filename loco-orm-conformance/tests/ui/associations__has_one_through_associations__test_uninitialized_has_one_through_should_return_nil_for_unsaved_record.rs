// has_one_through_associations_test.rb:233 `Member.new.club` answers nil. A `NewMember` builder has no `club`: an association is read from a stored record that was
// loaded with it.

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
#[has_one(membership: Membership)]
#[has_one(club: Club, through = membership, source = club)]
pub struct Member {
    pub id: Id<Member>,
}

fn read() {
    let _ = Member::new().club();
}

fn main() {}
// probe-expects: E0599
