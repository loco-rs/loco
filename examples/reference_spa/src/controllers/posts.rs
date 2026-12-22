#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    models::posts::Post,
    views::{
        common::{ApiError, Page},
        posts::{CreatePost, PostView, UpdatePost},
    },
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

#[debug_handler(state = AppContext)]
pub async fn index(_auth: auth::JWT, Query(params): Query<ListParams>) -> Result<Response> {
    let page = Post::listed(params.status.as_deref())
        .paginate(params.pagination.page, params.pagination.page_size)
        .await?;
    Ok(Json(Page::<PostView>::from_orm(page)).into_response())
}

#[debug_handler(state = AppContext)]
pub async fn show(_auth: auth::JWT, Path(id): Path<Id<Post>>) -> Result<Response> {
    let Some(post) = Post::find_by(Post::id.eq(id)).await? else {
        return Ok(not_found("post not found"));
    };
    Ok(Json(PostView::from(post)).into_response())
}

#[debug_handler(state = AppContext)]
pub async fn create(_auth: auth::JWT, Json(params): Json<CreatePost>) -> Result<Response> {
    let post = Post::create_from(params).await?;
    Ok((StatusCode::CREATED, Json(PostView::from(post))).into_response())
}

#[debug_handler(state = AppContext)]
pub async fn update(
    _auth: auth::JWT,
    Path(id): Path<Id<Post>>,
    Json(params): Json<UpdatePost>,
) -> Result<Response> {
    let Some(post) = Post::find_by(Post::id.eq(id)).await? else {
        return Ok(not_found("post not found"));
    };
    let post = post.update_from(params).await?;
    Ok(Json(PostView::from(post)).into_response())
}

#[debug_handler(state = AppContext)]
pub async fn destroy(_auth: auth::JWT, Path(id): Path<Id<Post>>) -> Result<Response> {
    let Some(post) = Post::find_by(Post::id.eq(id)).await? else {
        return Ok(not_found("post not found"));
    };
    post.destroy().await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
