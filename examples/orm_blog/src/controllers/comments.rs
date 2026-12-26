use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    models::{comment::Comment, post::Post, user::User},
    views::posts::CommentView,
};

#[derive(Debug, Deserialize)]
pub struct CommentParams {
    pub body: String,
}

pub async fn create(
    CurrentUser(user): CurrentUser<User>,
    Record(post): Record<Post>,
    Json(params): Json<CommentParams>,
) -> Result<Response> {
    let comment = Comment::add(&post, &user, &params.body).await?;
    format::render()
        .status(StatusCode::CREATED)
        .json(CommentView::new(&comment, &user))
}

/// The post's author moderates.
pub async fn approve(
    CurrentUser(user): CurrentUser<User>,
    Record(comment): Record<Comment>,
) -> Result<Response> {
    let comment = comment.approve_as(&user).await?;
    let author = User::find(comment.author_id).await?;
    format::json(CommentView::new(&comment, &author))
}
