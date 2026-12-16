#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use loco_rs::prelude::*;

use crate::{
    dtos::{
        common::Page,
        posts::{CreatePost, PostDto, UpdatePost},
    },
    models::posts::Post,
};

#[debug_handler]
async fn list(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Query(pagination): Query<PaginationQuery>,
) -> Result<Json<Page<PostDto>>> {
    let page = Post::query()
        .order_by(Post::id)
        .paginate(pagination.page, pagination.page_size, &ctx.db)
        .await?;

    Ok(Json(Page::from_orm(page)))
}

#[debug_handler]
async fn get_one(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    let item = Post::find(Id::new(id), &ctx.db).await?;
    Ok(Json(PostDto::from(item)).into_response())
}

#[debug_handler]
async fn create(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Json(params): Json<CreatePost>,
) -> Result<Response> {
    let item = Post::new()
        .title(params.title)
        .content(params.content)
        .create(&ctx.db)
        .await?;

    Ok((StatusCode::CREATED, Json(PostDto::from(item))).into_response())
}

#[debug_handler]
async fn update(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(params): Json<UpdatePost>,
) -> Result<Response> {
    let item = Post::find(Id::new(id), &ctx.db)
        .await?
        .change()
        .title(params.title)
        .content(params.content)
        .update(&ctx.db)
        .await?;

    Ok(Json(PostDto::from(item)).into_response())
}

#[debug_handler]
async fn remove(
    _auth: auth::JWT,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    Post::find(Id::new(id), &ctx.db)
        .await?
        .destroy(&ctx.db)
        .await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .get("/", list)
        .post("/", create)
        .get("/{id}", get_one)
        .put("/{id}", update)
        .delete("/{id}", remove)
}
