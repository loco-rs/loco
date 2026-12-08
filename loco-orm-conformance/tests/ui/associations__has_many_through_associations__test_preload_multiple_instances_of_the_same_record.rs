// has_many_through_associations_test.rb:126 `assert_no_queries { preloaded_clubs.each(&:membership) }` after `preload(:membership)`. The accessor exists only on a row read with that relation; a row read with a join but no `with` has no `membership()`.

use loco_orm::prelude::*;

#[model(table = "clubs")]
#[has_one(membership: Membership)]
pub struct Club {
    pub id: Id<Club>,
}

#[model(table = "memberships")]
#[belongs_to(club: Club)]
pub struct Membership {
    pub id: Id<Membership>,
    pub club_id: Id<Club>,
}

async fn probe(db: &Db) -> Result<()> {
    let clubs = Club::query().all(db).await?;
    for club in &clubs {
        let _ = club.membership();
    }
    Ok(())
}

fn main() {}

// probe-expects: E0599 (an accessor exists only on a row read with its relation: the guarantee is the missing method)
