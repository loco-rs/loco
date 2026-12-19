use loco_rs::prelude::*;

use crate::{
    dtos::{
        common::Page,
        posts::{PostDto, TagDto},
    },
    models::{
        posts::{Listing, Post},
        tags::Tag,
    },
};

#[debug_handler]
async fn index(State(ctx): State<AppContext>) -> Result<Response> {
    let tags = Tag::query().order(Tag::name).all().on(&ctx.db).await?;
    format::json(tags.iter().map(TagDto::from).collect::<Vec<_>>())
}

#[debug_handler]
async fn posts(
    State(ctx): State<AppContext>,
    Path(slug): Path<String>,
    Query(paging): Query<PaginationQuery>,
) -> Result<Response> {
    let tag = Tag::find_by_slug(&slug, &ctx.db).await.required()?;
    let listing = Listing {
        tag: Some(tag.slug),
        author: None,
    };
    let page = Post::published_page(&listing, paging.page, paging.page_size, &ctx.db).await?;
    format::json(Page::<PostDto>::from_orm(page))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/tags")
        .add("/", get(index))
        .add("/{slug}/posts", get(posts))
}
