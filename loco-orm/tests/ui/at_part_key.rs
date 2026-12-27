include!("support/models.rs");

use loco_orm::{Id, Part};

fn key_is_not_assignable() {
    // The key is not written by an assignment: no setter, no part.
    let _ = Part::<Post>::new(Post::id, Id::<Post>::new(1));
}

fn main() {}
