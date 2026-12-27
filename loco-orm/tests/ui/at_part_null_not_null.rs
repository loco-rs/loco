include!("support/models.rs");

use loco_orm::Part;

fn null_into_a_required_column() {
    // `Post::title` is `NOT NULL`: an aggregate cannot map nil onto it.
    let _ = Part::<Post>::null(Post::title);
}

fn main() {}
