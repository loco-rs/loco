// A custom tag is named by a typed `TagName`, never a bare string (D230).

use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagName};
use loco_orm::statement_cache::StatementCache;

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub owner: Option<String>,
}

fn main() {
    QueryLogs::new().tag(Tag::fixed("request_id", "9f2"));
}
