//! A model is not a response, and its `Serialize` is not the way to make it
//! one.
use loco_rs::prelude::*;

struct Post {
    title: String,
}

async fn show(Path(_id): Path<i64>) -> Result<Post> {
    Ok(Post { title: String::new() })
}

async fn show_json(Path(_id): Path<i64>) -> Result<Response> {
    let post = Post { title: String::new() };
    format::json(post)
}

fn main() {
    let mut routes = RouteSet::new();
    routes.get("/posts/{id}", show);
    routes.get("/posts/{id}.json", show_json);
}
