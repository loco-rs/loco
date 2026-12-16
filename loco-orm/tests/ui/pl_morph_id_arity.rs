// `id = (..)` names the id columns of a composite-key target; a single-key target
// has a different arity, and the mismatch is a compile error.
use loco_orm::prelude::*;

#[model(table_name = "pl_posts")]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "pl_pins")]
pub struct Pin {
    pub id: Id<Pin>,
    #[polymorphic(Post, id = (target_a, target_b))]
    pub target: Option<PinTarget>,
}

fn main() {}
