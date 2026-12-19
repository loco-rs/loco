use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    dtos::posts::{Feed, PostDetailDto},
    models::posts::{Post, PostInput, PostPatch},
};

#[derive(Debug, Deserialize)]
struct FeedParams {
    #[serde(default = "one")]
    page: u64,
    #[serde(default = "twenty")]
    per_page: u64,
    tag: Option<String>,
}

fn one() -> u64 {
    1
}
fn twenty() -> u64 {
    20
}

#[debug_handler]
async fn index(State(ctx): State<AppContext>, Query(p): Query<FeedParams>) -> Result<Response> {
    tracing::debug!(run = 23);
    let page = Post::feed(p.page, p.per_page, p.tag.as_deref(), &ctx.db).await?;
    format::json(Feed::from(page))
}

#[debug_handler]
async fn show(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    let post = Post::find_detailed(id, &ctx.db).await?;
    format::json(serde_json::json!({ "data": PostDetailDto::from(post) }))
}

#[debug_handler]
async fn create(State(ctx): State<AppContext>, Json(new): Json<PostInput>) -> Result<Response> {
    let post = Post::create_with_tags(&new, &ctx.db).await?;
    let post = Post::find_detailed(post.id.into_inner(), &ctx.db).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "data": PostDetailDto::from(post) })),
    )
        .into_response())
}

#[debug_handler]
async fn update(
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(changes): Json<PostPatch>,
) -> Result<Response> {
    Post::find(Id::new(id))
        .on(&ctx.db)
        .await?
        .update_with(&changes, &ctx.db)
        .await?;
    let post = Post::find_detailed(id, &ctx.db).await?;
    format::json(serde_json::json!({ "data": PostDetailDto::from(post) }))
}

#[debug_handler]
async fn remove(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    Post::find(Id::new(id))
        .on(&ctx.db)
        .await?
        .delete()
        .on(&ctx.db)
        .await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .add("/", get(index).post(create))
        .add("/{id}", get(show).patch(update).delete(remove))
}
