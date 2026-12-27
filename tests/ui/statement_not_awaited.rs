//! A statement without `.await` does nothing. New apps deny the lint.
#![deny(unused_must_use)]
use loco_rs::prelude::*;

#[model(crate = loco_rs::orm)]
struct Post {
    id: Id<Post>,
    title: String,
}

async fn destroy(post: Post) -> Result<Response> {
    post.destroy();
    format::empty()
}

fn main() {
    let _ = destroy;
}
