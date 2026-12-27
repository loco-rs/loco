include!("support/models.rs");

use loco_orm::Part;

fn another_models_column() {
    // A part of a post's aggregate writes a column of a post: `Comment::body` is a comment's.
    let _ = Part::<Post>::new(Comment::body, "x");
}

fn main() {}
