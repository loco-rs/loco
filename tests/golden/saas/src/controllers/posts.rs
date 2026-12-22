#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use loco_rs::prelude::*;

use crate::{
    models::posts::Post,
    views::{common::Page, posts::PostView},
};

/// What a client may send: the owner key is never in it.
#[derive(serde::Deserialize)]
pub struct Params {
    title: String,
    content: Option<String>,
}

#[debug_handler]
pub async fn index(
    Query(pagination): Query<PaginationQuery>,
) -> Result<Json<Page<PostView>>> {
    let page = Post::query()
        .order(Post::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;

    Ok(Json(Page::from_orm(page)))
}

#[debug_handler]
pub async fn show(
    Path(id): Path<Id<Post>>,
) -> Result<Response> {
    let item = Post::find(id).await?;
    Ok(Json(PostView::new(&item)).into_response())
}

#[debug_handler]
pub async fn create(
    Json(params): Json<Params>,
) -> Result<Response> {
    let item = Post::create(
        Post::new()
            .set(Post::title, params.title)
            .set(Post::content, params.content),
    )
    .await?;

    Ok((StatusCode::CREATED, Json(PostView::new(&item))).into_response())
}

#[debug_handler]
pub async fn update(
    Path(id): Path<Id<Post>>,
    Json(params): Json<Params>,
) -> Result<Response> {
    let item = Post::find(id).await?;
    let item = item
        .change()
        .set(Post::title, params.title)
        .set(Post::content, params.content)
        .update()
        .await?;

    Ok(Json(PostView::new(&item)).into_response())
}

#[debug_handler]
pub async fn destroy(
    Path(id): Path<Id<Post>>,
) -> Result<Response> {
    let item = Post::find(id).await?;
    item.destroy().await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}
