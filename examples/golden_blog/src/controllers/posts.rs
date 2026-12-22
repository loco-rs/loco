use loco_rs::prelude::*;

use crate::{models::post::Post, views::posts::PostView};

pub async fn show(inertia: Inertia, Path(id): Path<i64>) -> Result<Response> {
    // new
    let post = Post::published().find(id).await?;
    inertia.render("Posts/Show", PostView::new(&post)) // new
}
