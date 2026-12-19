use loco_rs::prelude::*;

use crate::{
    dtos::{
        common::Page,
        posts::{PostDetailDto, PostDto},
    },
    models::{
        posts::{CreateParams, Listing, Post, UpdateParams},
        users::User,
    },
    workers::reading_time::{PostArgs, ReadingTimeWorker},
};

#[debug_handler]
async fn index(
    State(ctx): State<AppContext>,
    Query(paging): Query<PaginationQuery>,
    Query(listing): Query<Listing>,
) -> Result<Response> {
    let page = Post::published_page(&listing, paging.page, paging.page_size, &ctx.db).await?;
    format::json(Page::<PostDto>::from_orm(page))
}

#[debug_handler]
async fn show(
    jwt: Option<auth::JWT>,
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
) -> Result<Response> {
    let viewer = match jwt {
        Some(jwt) => Some(User::find_by_pid(&jwt.claims.pid, &ctx.db).await?),
        None => None,
    };
    let post = Post::find_detail(&slug, viewer.as_ref(), &ctx.db)
        .await
        .required()?;
    format::json(PostDetailDto::from(post))
}

#[debug_handler]
async fn create(
    auth: auth::JWTWithUser<User>,
    State(ctx): State<AppContext>,
    Json(params): Json<CreateParams>,
) -> Result<Response> {
    let post = Post::create_draft(&auth.user, &params, &ctx.db).await?;
    let listed = Post::find_listed(post.id, &ctx.db).await?;
    Ok((StatusCode::CREATED, Json(PostDto::from(listed))).into_response())
}

#[debug_handler]
async fn update(
    auth: auth::JWTWithUser<User>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
    Json(params): Json<UpdateParams>,
) -> Result<Response> {
    let post = Post::find_owned(id, &auth.user, &ctx.db).await?;
    let post = post.update_with(&params, &ctx.db).await?;
    format::json(PostDto::from(Post::find_listed(post.id, &ctx.db).await?))
}

#[debug_handler]
async fn publish(
    auth: auth::JWTWithUser<User>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    let post = Post::find_owned(id, &auth.user, &ctx.db).await?;
    let post = post.publish(&ctx.db).await?;
    ReadingTimeWorker::perform_later(
        &ctx,
        PostArgs {
            id: post.id.into_inner(),
        },
    )
    .await?;
    format::json(PostDto::from(Post::find_listed(post.id, &ctx.db).await?))
}

#[debug_handler]
async fn remove(
    auth: auth::JWTWithUser<User>,
    State(ctx): State<AppContext>,
    Path(id): Path<i64>,
) -> Result<Response> {
    Post::find_owned(id, &auth.user, &ctx.db)
        .await?
        .destroy()
        .on(&ctx.db)
        .await?;
    format::empty()
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/posts")
        .add("/", get(index).post(create))
        // One path, one parameter name: `show` reads it as a slug, the writes as an id.
        .add("/{key}", get(show).patch(update).delete(remove))
        .add("/{key}/publish", post(publish))
}
