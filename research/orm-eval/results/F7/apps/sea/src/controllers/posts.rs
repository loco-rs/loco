use axum::http::StatusCode;
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    dtos::posts::{Feed, PostDetailDto},
    models::{
        _entities::posts::Entity as Posts,
        posts::{NewPost, PostPatch},
        validation::unprocessable,
    },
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
    let page = Posts::feed(&ctx.db, p.page, p.per_page, p.tag.as_deref()).await?;
    format::json(Feed::from(&page))
}

#[debug_handler]
async fn show(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    let post = Posts::find_detailed(&ctx.db, id).await?;
    format::json(serde_json::json!({ "data": PostDetailDto::from(&post) }))
}

#[debug_handler]
async fn create(State(ctx): State<AppContext>, Json(new): Json<NewPost>) -> Result<Response> {
    let post = Posts::create_with_tags(&ctx.db, &new)
        .await
        .map_err(unprocessable)?;
    let post = Posts::find_detailed(&ctx.db, post.id).await?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "data": PostDetailDto::from(&post) })),
    )
        .into_response())
}

#[debug_handler]
async fn update(
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(patch): Json<PostPatch>,
) -> Result<Response> {
    let post = Posts::find_by_id(id)
        .one(&ctx.db)
        .await?
        .ok_or(ModelError::EntityNotFound)?;
    post.update_with(&ctx.db, &patch)
        .await
        .map_err(unprocessable)?;
    let post = Posts::find_detailed(&ctx.db, id).await?;
    format::json(serde_json::json!({ "data": PostDetailDto::from(&post) }))
}

#[debug_handler]
async fn remove(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    Posts::find_by_id(id)
        .one(&ctx.db)
        .await?
        .ok_or(ModelError::EntityNotFound)?
        .delete(&ctx.db)
        .await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .add("/", get(index).post(create))
        .add("/{id}", get(show).patch(update).delete(remove))
}
