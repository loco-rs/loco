// The enum of a `#[polymorphic]` field cannot take the name of a type `#[model]` writes.
use loco_orm::prelude::*;

#[model]
pub struct Post {
    pub id: Id<Post>,
}

#[model]
pub struct Audit {
    pub id: Id<Audit>,
    #[polymorphic(Post)]
    pub changes: Option<AuditChanges>,
}

fn main() {}
