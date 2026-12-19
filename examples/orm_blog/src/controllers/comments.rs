use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    dtos::{posts::CommentDto, users::AuthorDto},
    models::{comments::Comment, posts::Post, users::User},
};

#[derive(Debug, Deserialize)]
pub struct CommentParams {
    pub body: String,
}

#[debug_handler]
async fn create(
    auth: auth::JWTWithUser<User>,
    State(ctx): State<AppContext>,
    Path(post_id): Path<i64>,
    Json(params): Json<CommentParams>,
) -> Result<Response> {
    let post = Post::find(Id::new(post_id)).on(&ctx.db).await?;
    let comment = Comment::add(&post, &auth.user, &params.body, &ctx.db).await?;
    let dto = CommentDto::new(&comment, AuthorDto::from(&auth.user));
    Ok((StatusCode::CREATED, Json(dto)).into_response())
}

/// The post's author moderates.
#[debug_handler]
async fn approve(
    auth: auth::JWTWithUser<User>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    let comment = Comment::approve_as(Id::new(id), &auth.user, &ctx.db).await?;
    let author = User::find(comment.author_id).on(&ctx.db).await?;
    format::json(CommentDto::new(&comment, AuthorDto::from(&author)))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api")
        .add("/posts/{id}/comments", post(create))
        .add("/comments/{id}/approve", post(approve))
}
