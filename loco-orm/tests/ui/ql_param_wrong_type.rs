// A cached statement is called with the types it was declared with (D230).

use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagName};
use loco_orm::statement_cache::StatementCache;

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub owner: Option<String>,
}

async fn run(db: &Db) {
    let cache = StatementCache::<Item, (String,)>::new(|(owner,)| Item::filter(Item::owner.eq(owner)));
    cache.execute((1_i32,)).on(db).await;
}

fn main() {}
