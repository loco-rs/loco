// quoting_test.rb:199 `quote(30.minutes)` raises `TypeError: can't quote
// ActiveSupport::Duration`. A duration has no SQL representation as a condition's value.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

async fn find(db: &Db) -> Result<Vec<Topic>> {
    let thirty_minutes = std::time::Duration::from_secs(30 * 60);
    Topic::query().filter(Topic::title.eq(thirty_minutes)).all().on(db).await
}

fn main() {}
