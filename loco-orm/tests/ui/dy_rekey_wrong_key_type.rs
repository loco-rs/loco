include!("support/models.rs");

fn rekey_with_another_models_id(post: Post, user: User) {
    // A post's key is an `Id<Post>`: a user's id cannot be assigned to it.
    let _ = post.change().rekey(user.id);
}

fn main() {}
