use loco_rs::prelude::*;

use crate::{
    models::{
        post::{Listing, Post},
        tag::Tag,
    },
    views::posts::{PostView, TagView},
};

pub async fn index() -> Result<Response> {
    let tags = Tag::query().order(Tag::name).all().await?;
    format::json(tags.iter().map(TagView::new).collect::<Vec<_>>())
}

pub async fn posts(Path(slug): Path<String>, Query(p): Query<PaginationQuery>) -> Result<Response> {
    let tag = Tag::find_by_slug(&slug).await.required()?;
    let listing = Listing {
        tag: Some(tag.slug),
        author: None,
    };
    let page = Post::published_page(&listing, p.page, p.page_size).await?;
    format::json(Pager::from(page.map(|post| PostView::new(&post))))
}
