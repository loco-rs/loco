// `dependent = nullify` on a `has_many(.., as = ..)` clears the target's polymorphic
// reference, so that field must be `Option<..>`.
use loco_orm::prelude::*;

#[model(table = "pl_posts")]
#[has_many(pins: Pin, as = target, dependent = nullify)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table = "pl_pins")]
pub struct Pin {
    pub id: Id<Pin>,
    #[morph_to(Post)]
    pub target: PinTarget,
}

fn main() {}
