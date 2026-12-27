include!("support/models.rs");

fn another_models_relation(post: Post) {
    // `association_changed` names a relation of the changeset's own model: `Comment::post`
    // links a comment, not a post.
    let _ = post.change().association_changed(Comment::post);
}

fn main() {}
