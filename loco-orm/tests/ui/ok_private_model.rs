//! A model may be private to its module.
use loco_orm::prelude::*;

#[model]
struct User {
    id: Id<User>,
    name: String,
}

mod inner {
    use loco_orm::prelude::*;

    #[model]
    pub(super) struct Tag {
        id: Id<Tag>,
        name: String,
    }
}

fn main() {
    let _ = User::query();
    let _ = inner::Tag::query();
}
