use axum::http::StatusCode;
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    dtos::posts::CommentDto,
    models::{
        _entities::{comments, posts, users},
        validation::unprocessable,
    },
};

#[derive(Debug, Deserialize)]
struct NewComment {
    author_id: i64,
    body: String,
}

#[debug_handler]
async fn create(
    State(ctx): State<AppContext>,
    Path(post_id): Path<i64>,
    Json(new): Json<NewComment>,
) -> Result<Response> {
    let post = posts::Entity::find_by_id(post_id)
        .one(&ctx.db)
        .await?
        .ok_or(ModelError::EntityNotFound)?;
    let comment = comments::ActiveModel {
        post_id: ActiveValue::Set(post.id),
        author_id: ActiveValue::Set(new.author_id),
        body: ActiveValue::Set(new.body),
        ..Default::default()
    }
    .insert(&ctx.db)
    .await
    .map_err(|e| unprocessable(e.into()))?;
    let author = users::Entity::find_by_id(comment.author_id)
        .one(&ctx.db)
        .await?
        .ok_or(ModelError::EntityNotFound)?;
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "data": CommentDto::new(&comment, &author) })),
    )
        .into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .add("/{id}/comments", post(create))
}
