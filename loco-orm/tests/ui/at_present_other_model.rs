include!("support/models.rs");

use loco_orm::Attributes;

fn another_models_column(post: Post) {
    // `present` takes a column of the record's own model.
    let _ = post.present(Comment::body);
}

fn main() {}
