// `Pending::build` takes a has_many relation of the model whose hook it is; a has_one, a
// belongs_to or another model's relation is a compile error (D416).
use loco_orm::prelude::*;

#[model(table_name = "bk_owners", callbacks)]
#[has_one(profile: Profile, foreign_key = owner_id)]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table_name = "bk_profiles")]
pub struct Profile {
    pub id: Id<Profile>,
    pub owner_id: Option<Id<Owner>>,
}

impl Callbacks for Owner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save_with_children(|_, pending| {
            pending.build(Owner::profile, Profile::new());
            Ok(())
        });
    }
}

fn main() {}
