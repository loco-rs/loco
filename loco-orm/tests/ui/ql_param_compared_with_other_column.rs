// A parameter stands where a value of its own type goes: a `String` slot is not an `Id` (D230).

use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagName};
use loco_orm::statement_cache::StatementCache;

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub owner: Option<String>,
}

fn main() {
    StatementCache::<Item, (String,)>::new(|(owner,)| Item::filter(Item::id.eq(owner)));
}
