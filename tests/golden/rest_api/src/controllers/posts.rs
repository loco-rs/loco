use axum::http::{header, StatusCode};
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    models::post::Post,
    views::posts::PostView,
};

/// What a client may send.
#[derive(Deserialize)]
pub struct PostParams {
    pub title: String,
    pub content: Option<String>,
}

pub async fn index(
    Query(pagination): Query<PaginationQuery>,
) -> Result<Response> {
    let page = Post::query()
        .order(Post::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;
    format::json(Pager::from(page.map(|post| PostView::new(&post))))
}

pub async fn show(
    Record(post): Record<Post>,
) -> Result<Response> {
    format::json(PostView::new(&post))
}

pub async fn create(
    Json(params): Json<PostParams>,
) -> Result<Response> {
    let post = Post::new()
        .set(Post::title, params.title)
        .set(Post::content, params.content)
        .create()
        .await?;
    let location = path(show, &post)?;
    format::render()
        .status(StatusCode::CREATED)
        .header(header::LOCATION, location)
        .json(PostView::new(&post))
}

pub async fn update(
    Record(post): Record<Post>,
    Json(params): Json<PostParams>,
) -> Result<Response> {
    let post = post
        .change()
        .set(Post::title, params.title)
        .set(Post::content, params.content)
        .update()
        .await?;
    format::json(PostView::new(&post))
}

pub async fn destroy(
    Record(post): Record<Post>,
) -> Result<Response> {
    post.destroy().await?;
    format::render().status(StatusCode::NO_CONTENT).empty()
}
