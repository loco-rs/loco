// The query-log context is a `QueryContext` value, not a string map (D230).

use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagName};
use loco_orm::statement_cache::StatementCache;

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub owner: Option<String>,
}

fn handle(db: &Db) {
    let context: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    db.with_query_context(context);
}

fn main() {}
