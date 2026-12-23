//! The pages of `Post`, in `assets/views/posts/`.

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{
    models::post::Post,
    views::posts::PostView,
};

/// What the form sends.
#[derive(Clone, Deserialize, Serialize)]
pub struct PostParams {
    pub title: String,
    #[serde(default, deserialize_with = "loco_rs::controller::form::blank_as_none")]
    pub content: Option<String>,
}

pub async fn index(
    ViewEngine(v): ViewEngine<TeraView>,
    Query(pagination): Query<PaginationQuery>,
) -> Result<Response> {
    let page = Post::query()
        .order(Post::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;
    let page = page.map(|post| PostView::new(&post));
    format::view(&v, "posts/index.html", data!({ "page": Pager::from(page) }))
}

pub async fn show(
    ViewEngine(v): ViewEngine<TeraView>,
    Record(post): Record<Post>,
) -> Result<Response> {
    format::view(&v, "posts/show.html", data!({ "item": PostView::new(&post) }))
}

pub async fn new(ViewEngine(v): ViewEngine<TeraView>) -> Result<Response> {
    format::view(&v, "posts/new.html", data!({}))
}

/// Shows the new row, or the form again with what the model refused.
pub async fn create(
    session: Session,
    Form(params): Form<PostParams>,
) -> Result<Response> {
    let input = params.clone();
    let created = Post::new()
        .set(Post::title, params.title)
        .set(Post::content, params.content)
        .create()
        .await;
    let (session, to) = match created {
        Ok(post) => (
            session.flash("notice", "Post was created.")?,
            path(show, &post)?,
        ),
        Err(orm::Error::Validation(errors)) => (session.flash_errors(&errors.into())?.flash_input(&input)?, path(new, ())?),
        Err(err) => return Err(err.into()),
    };
    format::render().session(session)?.redirect(&to)
}

pub async fn edit(
    ViewEngine(v): ViewEngine<TeraView>,
    Record(post): Record<Post>,
) -> Result<Response> {
    format::view(&v, "posts/edit.html", data!({ "item": PostView::new(&post) }))
}

/// Shows the row, or the form again with what the model refused.
pub async fn update(
    session: Session,
    Record(post): Record<Post>,
    Form(params): Form<PostParams>,
) -> Result<Response> {
    let input = params.clone();
    let id = post.id;
    let updated = post
        .change()
        .set(Post::title, params.title)
        .set(Post::content, params.content)
        .update()
        .await;
    let (session, to) = match updated {
        Ok(_) => (
            session.flash("notice", "Post was updated.")?,
            path(show, id)?,
        ),
        Err(orm::Error::Validation(errors)) => (session.flash_errors(&errors.into())?.flash_input(&input)?, path(edit, id)?),
        Err(err) => return Err(err.into()),
    };
    format::render().session(session)?.redirect(&to)
}

pub async fn destroy(
    session: Session,
    Record(post): Record<Post>,
) -> Result<Response> {
    post.destroy().await?;
    let session = session.flash("notice", "Post was deleted.")?;
    format::render().session(session)?.redirect(&path(index, ())?)
}
