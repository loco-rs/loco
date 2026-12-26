// collection_cache_key_test.rb:215 `topics.cache_key(:published_at)` raises `StatementInvalid`
// (no such column). The timestamp is a typed column of the query's model: a column of another
// model does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

#[model(table_name = "developers")]
pub struct Developer {
    pub id: Id<Developer>,
    pub legacy_updated_at: Option<NaiveDateTime>,
}

async fn key(db: &Db) -> Result<String> {
    Topic::query()
        .cache_key_with(Developer::legacy_updated_at).on(db)
        .await
}

fn main() {}
