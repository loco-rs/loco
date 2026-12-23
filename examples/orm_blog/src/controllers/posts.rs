use loco_rs::prelude::*;

use crate::{
    jobs::reading_time_job::ReadingTimeJob,
    models::{
        post::{CreateParams, Listing, Post, UpdateParams},
        user::User,
    },
    views::posts::{PostDetailView, PostView},
};

pub async fn index(
    Query(p): Query<PaginationQuery>,
    Query(listing): Query<Listing>,
) -> Result<Response> {
    let page = Post::published_page(&listing, p.page, p.page_size).await?;
    format::json(Pager::from(page.map(|post| PostView::new(&post))))
}

pub async fn show(
    MaybeCurrentUser(viewer): MaybeCurrentUser<User>,
    Path(slug): Path<String>,
) -> Result<Response> {
    let post = Post::find_detail(&slug, viewer.as_ref()).await.required()?;
    format::json(PostDetailView::new(&post))
}

pub async fn create(
    CurrentUser(user): CurrentUser<User>,
    Json(params): Json<CreateParams>,
) -> Result<Response> {
    let post = Post::create_draft(&user, &params).await?;
    let post = Post::find_listed(post.id).await?;
    format::render()
        .status(StatusCode::CREATED)
        .json(PostView::new(&post))
}

pub async fn update(
    CurrentUser(user): CurrentUser<User>,
    Record(post): Record<Post>,
    Json(params): Json<UpdateParams>,
) -> Result<Response> {
    let post = post.owned_by(&user)?.update_with(&params).await?;
    format::json(PostView::new(&Post::find_listed(post.id).await?))
}

pub async fn publish(
    State(ctx): State<AppContext>,
    CurrentUser(user): CurrentUser<User>,
    Record(post): Record<Post>,
) -> Result<Response> {
    let post = post.owned_by(&user)?.publish().await?;
    ReadingTimeJob::perform_later(&ctx, &post).await?;
    format::json(PostView::new(&Post::find_listed(post.id).await?))
}

pub async fn destroy(
    CurrentUser(user): CurrentUser<User>,
    Record(post): Record<Post>,
) -> Result<Response> {
    post.owned_by(&user)?.destroy().await?;
    format::empty()
}
