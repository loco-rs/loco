// A statement-cache parameter has one of the supported types (D230): a `bool` has no stand-in
// value the renderer's output can be searched for, so it is refused where it is declared.

use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagName};
use loco_orm::statement_cache::StatementCache;

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub owner: Option<String>,
}

fn main() {
    StatementCache::<Item, (bool,)>::new(|(_flag,)| Item::query());
}
