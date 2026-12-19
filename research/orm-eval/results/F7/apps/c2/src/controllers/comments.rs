use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
    dtos::posts::CommentDto,
    models::{comments::Comment, posts::Post, users::User},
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
    let post = Post::find(Id::new(post_id)).on(&ctx.db).await?;
    let comment = Comment::new()
        .set(Comment::post_id, post.id)
        .set(Comment::author_id, Id::new(new.author_id))
        .set(Comment::body, new.body)
        .create()
        .on(&ctx.db)
        .await?;
    let author = User::find(comment.author_id).on(&ctx.db).await?;
    let dto = CommentDto::new(&comment, &author);
    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({ "data": dto })),
    )
        .into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .add("/{id}/comments", post(create))
}
