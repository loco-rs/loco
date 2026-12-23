use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    models::{post::Post, user::User},
    views::posts::{CreatePost, PostView, UpdatePost},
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

pub async fn index(
    CurrentUser(_user): CurrentUser<User>,
    Query(params): Query<ListParams>,
) -> Result<Response> {
    let page = Post::listed(params.status.as_deref())
        .paginate(params.pagination.page, params.pagination.page_size)
        .await?;
    format::json(Pager::from(page.map(|post| PostView::new(&post))))
}

pub async fn show(
    CurrentUser(_user): CurrentUser<User>,
    Record(post): Record<Post>,
) -> Result<Response> {
    format::json(PostView::new(&post))
}

pub async fn create(
    CurrentUser(_user): CurrentUser<User>,
    Json(params): Json<CreatePost>,
) -> Result<Response> {
    let post = Post::create_from(params).await?;
    format::render()
        .status(StatusCode::CREATED)
        .json(PostView::new(&post))
}

pub async fn update(
    CurrentUser(_user): CurrentUser<User>,
    Record(post): Record<Post>,
    Json(params): Json<UpdatePost>,
) -> Result<Response> {
    let post = post.update_from(params).await?;
    format::json(PostView::new(&post))
}

pub async fn destroy(
    CurrentUser(_user): CurrentUser<User>,
    Record(post): Record<Post>,
) -> Result<Response> {
    post.destroy().await?;
    format::render().status(StatusCode::NO_CONTENT).empty()
}
