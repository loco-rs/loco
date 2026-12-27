use loco_rs::prelude::*;

use crate::{models::user::User, views::users::StatsView};

pub async fn stats(Record(author): Record<User>) -> Result<Response> {
    format::json(StatsView::new(&author.stats().await?))
}
