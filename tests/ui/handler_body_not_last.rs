//! The extractor that reads the body comes last. Without `#[debug_handler]`
//! the route says so.
use loco_rs::prelude::*;

#[derive(serde::Deserialize)]
struct PostParams {
    title: String,
}

async fn create(Json(params): Json<PostParams>, State(_ctx): State<AppContext>) -> Result<Response> {
    format::text(&params.title)
}

fn main() {
    let mut routes = RouteSet::new();
    routes.post("/posts", create);
}
