#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    dtos::{
        common::{ApiError, Page},
        posts::{CreatePost, PostDto, UpdatePost},
    },
    models::posts::Post,
};

/// A resource with its own filters composes them with the framework's
/// pagination rather than restating `page`/`page_size`: `#[serde(flatten)]`
/// puts both on the same query string.
#[derive(Debug, Deserialize)]
pub struct ListParams {
    pub status: Option<String>,
    #[serde(flatten)]
    pub pagination: PaginationQuery,
}

/// Build a 404 response shaped as the [`ApiError`] envelope.
fn not_found(message: &str) -> Response {
    let error = ApiError {
        code: "not_found".to_string(),
        message: message.to_string(),
        details: None,
    };
    (StatusCode::NOT_FOUND, Json(error)).into_response()
}

#[debug_handler]
async fn list(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(params): Query<ListParams>,
) -> Result<Json<Page<PostDto>>> {
    let page = Post::list(
        params.status.as_deref(),
        params.pagination.page,
        params.pagination.page_size,
        &ctx.db,
    )
    .await?;
    Ok(Json(Page::from_orm(page)))
}

#[debug_handler]
async fn get_one(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    let Some(post) = Post::find_by_id(id, &ctx.db).await? else {
        return Ok(not_found("post not found"));
    };
    Ok(Json(PostDto::from(post)).into_response())
}

#[debug_handler]
async fn create(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<CreatePost>,
) -> Result<Response> {
    let post = Post::create_from(params, &ctx.db).await?;
    Ok((StatusCode::CREATED, Json(PostDto::from(post))).into_response())
}

#[debug_handler]
async fn update(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(params): Json<UpdatePost>,
) -> Result<Response> {
    let Some(post) = Post::find_by_id(id, &ctx.db).await? else {
        return Ok(not_found("post not found"));
    };
    let post = post.update_from(params, &ctx.db).await?;
    Ok(Json(PostDto::from(post)).into_response())
}

#[debug_handler]
async fn remove(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    let Some(post) = Post::find_by_id(id, &ctx.db).await? else {
        return Ok(not_found("post not found"));
    };
    post.destroy(&ctx.db).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .add("/", get(list))
        .add("/", post(create))
        .add("/{id}", get(get_one))
        .add("/{id}", put(update))
        .add("/{id}", delete(remove))
}
