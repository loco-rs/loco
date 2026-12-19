use loco_rs::prelude::*;

use crate::{dtos::users::StatsDto, models::users::User};

#[debug_handler]
async fn stats(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    let author = User::find(Id::new(id)).on(&ctx.db).await?;
    format::json(StatsDto::from(author.stats(&ctx.db).await?))
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/authors")
        .add("/{id}/stats", get(stats))
}
