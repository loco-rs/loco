use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    models::post::{self, Post},
    views::posts::{PostStatus, PostView},
};

/// What a client may send.
#[derive(Deserialize)]
pub struct PostParams {
    pub title: String,
    pub content: String,
    pub status: PostStatus,
    pub price: Decimal,
    pub published_at: Option<Timestamp>,
}

/// Which posts to list.
#[derive(Deserialize)]
pub struct ListPosts {
    pub status: Option<PostStatus>,
    #[serde(flatten)]
    pub pagination: PaginationQuery,
}

pub async fn index(Query(ListPosts { status, pagination }): Query<ListPosts>) -> Result<Response> {
    let page = Post::listed(status.map(Into::into))
        .paginate(pagination.page, pagination.page_size)
        .await?;
    format::json(Pager::from(page.map(|post| PostView::new(&post))))
}

pub async fn show(Record(post): Record<Post>) -> Result<Response> {
    format::json(PostView::new(&post))
}

pub async fn create(Json(params): Json<PostParams>) -> Result<Response> {
    let post = Post::new()
        .set(Post::title, params.title)
        .set(Post::content, params.content)
        .set(Post::status, post::PostStatus::from(params.status))
        .set(Post::price, params.price)
        .set(Post::published_at, params.published_at)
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
        .set(Post::status, post::PostStatus::from(params.status))
        .set(Post::price, params.price)
        .set(Post::published_at, params.published_at)
        .update()
        .await?;
    format::json(PostView::new(&post))
}

pub async fn destroy(Record(post): Record<Post>) -> Result<Response> {
    post.destroy().await?;
    format::render().status(StatusCode::NO_CONTENT).empty()
}
