use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    jobs::notify_commenters_job::NotifyCommentersJob,
    models::{post::Post, user::User},
    views::posts::PostView,
};

#[derive(Deserialize)]
pub struct PostParams {
    pub title: String,
    pub body: String,
}

pub async fn index(Query(p): Query<PaginationQuery>) -> Result<Response> {
    let page = Post::published().paginate(p.page, p.page_size).await?;
    format::json(Pager::from(page.map(|post| PostView::new(&post))))
}

pub async fn show(Path(id): Path<i64>) -> Result<Response> {
    let post = Post::published().find(id).await?; // a draft answers 404
    format::json(PostView::new(&post))
}

pub async fn create(
    CurrentUser(user): CurrentUser<User>,
    Json(params): Json<PostParams>,
) -> Result<Response> {
    let post = Post::draft(&user, &params.title, &params.body).await?;
    let location = path(show, &post)?; // new: takes the record, as Rails' `location: @post`
    format::render()
        .status(StatusCode::CREATED)
        .header(header::LOCATION, location)
        .json(PostView::new(&post))
}

pub async fn update(
    State(ctx): State<AppContext>,
    CurrentUser(user): CurrentUser<User>,
    Record(post): Record<Post>, // new
    Json(params): Json<PostParams>,
) -> Result<Response> {
    let post = post
        .owned_by(&user)?
        .revise(&params.title, &params.body)
        .await?;
    NotifyCommentersJob::perform_later(&ctx, &post).await?; // new
    format::json(PostView::new(&post))
}

pub async fn destroy(
    CurrentUser(user): CurrentUser<User>,
    Record(post): Record<Post>,
) -> Result<Response> {
    // new
    post.owned_by(&user)?.destroy().await?;
    format::render().status(StatusCode::NO_CONTENT).empty()
}
