// belongs_to_associations_test.rb:1411 two `belongs_to ..., polymorphic: true` over one `foreign_type`/`foreign_key` pair (D447). The second
// field shares the first's columns, so both can be unset together: a non-`Option` alias is rejected when the model compiles.

use loco_orm::prelude::*;

#[model(table_name = "members")]
pub struct Member {
    pub id: Id<Member>,
}

#[model(table_name = "sponsors")]
pub struct Sponsor {
    pub id: Id<Sponsor>,
    #[polymorphic(Member, foreign_type = sponsorable_type, foreign_key = sponsorable_id)]
    pub sponsorable: Option<Sponsorable>,
    #[polymorphic(Member, foreign_type = sponsorable_type, foreign_key = sponsorable_id)]
    pub thing: Thing,
}

fn main() {}
