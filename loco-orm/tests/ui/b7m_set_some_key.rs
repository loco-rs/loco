use loco_orm::prelude::*;

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

// The key has no typed setter, so `set_some` does not take it either.
fn main() {
    let _ = Post::new().set(Post::title, "t");
    let _ = |post: Post| post.change().set_some(Post::id, Some(1));
}
